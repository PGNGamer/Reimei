using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;

namespace Reimei.UsbCreator
{
    public partial class MainWindow : Window
    {
        readonly string indexAddress;
        readonly bool demo;
        Manifest manifest;
        CancellationTokenSource stop;
        bool writing;          // the drive is being erased or written: closing now would leave it half done
        bool working;
        string lastStage = "";
        long speedBytes;
        readonly Stopwatch speedClock = new Stopwatch();
        readonly Stopwatch paint = Stopwatch.StartNew();
        double speed;

        public MainWindow(string indexAddress, bool demo)
        {
            this.indexAddress = indexAddress;
            this.demo = demo;
            InitializeComponent();
            Show(0);
            if (!demo) Loaded += (s, e) => LoadVersions();
        }

        // ---------- moving between the steps ----------

        void Show(int step)
        {
            var panels = new FrameworkElement[] { StepStart, StepDrive, StepWork, StepDone, StepError };
            for (int i = 0; i < panels.Length; i++) panels[i].Visibility = i == step ? Visibility.Visible : Visibility.Collapsed;
            var dots = new[] { Dot0, Dot1, Dot2, Dot3 };
            var on = (Brush)FindResource("Brand");
            var off = (Brush)FindResource("Line");
            for (int i = 0; i < dots.Length; i++) dots[i].Background = step < 4 && i <= step ? on : off;
        }

        void Fail(string message, string note = "")
        {
            ErrorText.Text = message;
            ErrorNote.Text = note;
            Show(4);
        }

        static string Friendly(Exception e)
        {
            if (e is AggregateException && e.InnerException != null) e = e.InnerException;
            if (e is UserError) return e.Message;
            if (e is System.Net.WebException) return "Could not reach the download server. Check your internet connection. (" + e.Message + ")";
            return e.Message;
        }

        // ---------- step 1: version ----------

        async void LoadVersions()
        {
            StartProblem.Visibility = Visibility.Collapsed;
            StartRetry.Visibility = Visibility.Collapsed;
            StartNext.IsEnabled = false;
            CardText.Text = "Getting ready…";
            try
            {
                var names = await Task.Run(() => Graphics.Names());
                string card;
                var pick = Graphics.Variant(names, out card);
                var variants = await Task.Run(() => Remote.GetVariants(indexAddress));
                VariantBox.ItemsSource = variants;
                // "all" is the installer for every PC and the default; the others carry one NVIDIA driver
                VariantBox.SelectedItem = variants.FirstOrDefault(v => v.Id == "all") ?? variants.FirstOrDefault();
                ShowVersions(variants, card, pick);
                StartNext.IsEnabled = VariantBox.SelectedItem != null;
            }
            catch (Exception e)
            {
                CardText.Text = "The list of versions could not be loaded.";
                StartProblem.Text = Friendly(e);
                StartProblem.Visibility = Visibility.Visible;
                StartRetry.Visibility = Visibility.Visible;
            }
        }

        /// <summary>With one entry in the list there is nothing to choose. With several, the list is
        /// a choice of graphics driver, and this PC's card is named with the entry that suits it.</summary>
        void ShowVersions(List<VariantInfo> variants, string card, string pick)
        {
            bool one = variants.Count <= 1;
            VariantBox.Visibility = one ? Visibility.Collapsed : Visibility.Visible;
            VariantLabel.Text = one ? "ONE DOWNLOAD FOR EVERY PC" : "GRAPHICS DRIVER";
            if (one)
            {
                CardText.Text = "Works with AMD, Intel and NVIDIA graphics. On a PC with an NVIDIA card, Reimei fetches the NVIDIA driver by itself after the first start, once the PC is online.";
                VariantHint.Visibility = Visibility.Collapsed;
                return;
            }
            var match = pick == "amd-intel" ? null : variants.FirstOrDefault(v => v.Id == pick);
            CardText.Text = card == null ? "Choose the driver for the PC that gets Reimei."
                : "This PC has: " + card + "." + (match == null ? "" : " If the USB drive is for this PC, \u201C" + match.Name + "\u201D has its driver ready from the first start.");
            VariantHint.Visibility = Visibility.Visible;
            ShowAbout();
        }

        void ShowAbout()
        {
            var v = VariantBox.SelectedItem as VariantInfo;
            VariantHint.Text = v == null || string.IsNullOrEmpty(v.About) ? " " : v.About;
        }

        void VariantChanged(object sender, SelectionChangedEventArgs e) { StartNext.IsEnabled = VariantBox.SelectedItem != null; ShowAbout(); }
        void StartRetryClick(object sender, RoutedEventArgs e) { LoadVersions(); }

        async void StartNextClick(object sender, RoutedEventArgs e)
        {
            var variant = VariantBox.SelectedItem as VariantInfo;
            if (variant == null) return;
            StartNext.IsEnabled = false;
            StartProblem.Visibility = Visibility.Collapsed;
            try
            {
                manifest = await Task.Run(() => Remote.GetManifest(variant.Manifest));
                DriveIntro.Text = "Reimei is a " + Fmt.Size(manifest.total_bytes) + " download. Everything on the drive you choose will be erased.";
                Show(1);
                RefreshDrives();
            }
            catch (Exception ex)
            {
                var web = ex as System.Net.WebException;
                bool missing = web != null && web.Response is System.Net.HttpWebResponse && (int)((System.Net.HttpWebResponse)web.Response).StatusCode == 404;
                StartProblem.Text = missing ? "This version of Reimei is not available for download yet." : Friendly(ex);
                StartProblem.Visibility = Visibility.Visible;
            }
            StartNext.IsEnabled = true;
        }

        // ---------- step 2: drive ----------

        async void RefreshDrives()
        {
            DriveProblem.Visibility = Visibility.Collapsed;
            EraseBox.IsChecked = false;
            try
            {
                var drives = await Task.Run(() => Drives.List());
                DriveList.ItemsSource = drives;
                DriveEmpty.Visibility = drives.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
                if (drives.Count == 1) DriveList.SelectedIndex = 0;
            }
            catch (Exception e)
            {
                DriveList.ItemsSource = null;
                DriveProblem.Text = Friendly(e);
                DriveProblem.Visibility = Visibility.Visible;
            }
            UpdateGo();
        }

        long NeededOnDrive { get { return manifest == null ? 0 : manifest.total_bytes + 300L * 1024 * 1024; } }

        void UpdateGo()
        {
            var drive = DriveList.SelectedItem as UsbDrive;
            bool fits = drive != null && drive.Size >= NeededOnDrive;
            if (drive != null && !fits)
            {
                DriveProblem.Text = "This drive is too small. Reimei needs a drive of at least " + Fmt.Size(NeededOnDrive) + ".";
                DriveProblem.Visibility = Visibility.Visible;
            }
            else if (drive != null) DriveProblem.Visibility = Visibility.Collapsed;
            DriveGo.IsEnabled = fits && EraseBox.IsChecked == true;
        }

        void DriveSelected(object sender, SelectionChangedEventArgs e) { EraseBox.IsChecked = false; UpdateGo(); }
        void DriveChanged(object sender, RoutedEventArgs e) { UpdateGo(); }
        void DriveBackClick(object sender, RoutedEventArgs e) { Show(0); }
        void DriveRefreshClick(object sender, RoutedEventArgs e) { RefreshDrives(); }

        async void DriveGoClick(object sender, RoutedEventArgs e)
        {
            var drive = DriveList.SelectedItem as UsbDrive;
            if (drive == null || manifest == null || EraseBox.IsChecked != true) return;
            await Run(drive);
        }

        // ---------- step 3: the work ----------

        async Task Run(UsbDrive drive)
        {
            var m = manifest;
            var folder = Work.CacheFolder;
            stop = new CancellationTokenSource();
            working = true;
            writing = false;
            lastStage = "";
            WorkCancel.Visibility = Visibility.Visible;
            WorkCancel.IsEnabled = true;
            WorkBar.IsIndeterminate = false;
            WorkBar.Value = 0;
            WorkTitle.Text = "Downloading Reimei";
            WorkDetail.Text = " ";
            Show(2);
            var report = new Progress<Status>(Paint);
            try
            {
                // room for the download on this PC (parts already here do not need it again)
                Directory.CreateDirectory(folder);
                long have = m.parts.Where(p => File.Exists(Path.Combine(folder, p.name))).Sum(p => p.size);
                var free = new DriveInfo(Path.GetPathRoot(folder)).AvailableFreeSpace;
                if (free < m.total_bytes - have + 200L * 1024 * 1024)
                    throw new UserError("This PC needs " + Fmt.Size(m.total_bytes - have) + " of free space on drive " + Path.GetPathRoot(folder) + " for the download. Free some space and try again.");

                await Task.Run(() => Work.Download(m, folder, report, stop.Token));

                // from here the drive is changed: no cancelling, no closing
                writing = true;
                WorkCancel.Visibility = Visibility.Hidden;
                WorkTitle.Text = "Preparing the USB drive";
                WorkDetail.Text = "Erasing " + drive.Title + " and formatting it.";
                WorkBar.IsIndeterminate = true;
                // the same disk must still be there, unchanged, before it is erased
                var now = await Task.Run(() => Drives.List().FirstOrDefault(d => d.Number == drive.Number));
                if (now == null || now.Size != drive.Size || now.Name != drive.Name)
                    throw new UserError("The USB drive changed or was unplugged before anything was erased. Choose the drive again.");
                var root = await Task.Run(() => Drives.Prepare(drive.Number, m.label));
                WorkBar.IsIndeterminate = false;
                WorkBar.Value = 0;
                await Task.Run(() => Work.CopyFiles(m, folder, root, report, CancellationToken.None));

                writing = false;
                working = false;
                DoneNote.Text = "The download (" + Fmt.Size(m.total_bytes) + ") is still on this PC, so another drive can be made without downloading again.";
                DoneDelete.Visibility = Visibility.Visible;
                Show(3);
            }
            catch (OperationCanceledException)
            {
                working = false;
                writing = false;
                Show(1);
                RefreshDrives();
            }
            catch (Exception ex)
            {
                bool touched = writing;
                working = false;
                writing = false;
                Fail(Friendly(ex), touched ? "The USB drive was being written when this happened, so it is not usable yet. Trying again erases it and starts the copy over; the download is kept." : "Nothing on the USB drive was changed. What was downloaded so far is kept.");
            }
        }

        void Paint(Status s)
        {
            if (!working) return;
            if (s.Stage != lastStage)
            {
                lastStage = s.Stage;
                speedClock.Restart();
                speedBytes = s.Done;
                speed = 0;
                WorkBar.IsIndeterminate = false;
                WorkTitle.Text = s.Stage == "download" ? "Downloading Reimei" : s.Stage == "check" ? "Checking the download" : "Copying Reimei to the USB drive";
            }
            else if (paint.ElapsedMilliseconds < 120 && s.Done < s.Total) return;
            paint.Restart();
            if (speedClock.ElapsedMilliseconds >= 1500)
            {
                speed = (s.Done - speedBytes) / speedClock.Elapsed.TotalSeconds;
                speedBytes = s.Done;
                speedClock.Restart();
            }
            WorkBar.Value = s.Total > 0 ? (double)s.Done / s.Total : 0;
            var text = Fmt.Size(s.Done) + " of " + Fmt.Size(s.Total);
            if (s.Stage != "check" && speed > 0)
            {
                text += "  ·  " + (speed / 1e6).ToString("0.0") + " MB a second";
                var left = TimeSpan.FromSeconds((s.Total - s.Done) / speed);
                if (left.TotalSeconds >= 5) text += "  ·  about " + (left.TotalMinutes >= 1.5 ? Math.Round(left.TotalMinutes) + " minutes" : "a minute") + " left";
            }
            WorkDetail.Text = text;
        }

        void WorkCancelClick(object sender, RoutedEventArgs e)
        {
            if (stop != null && !writing) { WorkCancel.IsEnabled = false; stop.Cancel(); }
        }

        // ---------- step 4 and errors ----------

        void DoneDeleteClick(object sender, RoutedEventArgs e)
        {
            Work.DeleteDownloads();
            DoneDelete.Visibility = Visibility.Collapsed;
            DoneNote.Text = "The download was deleted from this PC.";
        }

        void DoneAgainClick(object sender, RoutedEventArgs e) { Show(1); RefreshDrives(); }
        void ErrorAgainClick(object sender, RoutedEventArgs e) { if (manifest == null) { Show(0); LoadVersions(); } else { Show(1); RefreshDrives(); } }
        void CloseClick(object sender, RoutedEventArgs e) { Close(); }

        protected override void OnClosing(CancelEventArgs e)
        {
            if (writing)
            {
                e.Cancel = true;
                WorkNote.Text = "The USB drive is being written. Closing now would leave it unusable, so the window stays open until it is done.";
                return;
            }
            if (stop != null) stop.Cancel();
            base.OnClosing(e);
        }

        // ---------- example content, for the pictures the automatic test takes ----------

        public void Demo(int step)
        {
            if (step == 0)
            {
                var variants = new List<VariantInfo> {
                    new VariantInfo { Id = "all", Name = "Automatic: works on every PC", About = "Works with AMD, Intel and NVIDIA graphics. On an NVIDIA PC the driver downloads after the first start and needs one restart." },
                    new VariantInfo { Id = "nvidia", Name = "NVIDIA: RTX and GTX 16-series or newer", About = "NVIDIA's driver is on the USB drive and works from the first start." },
                    new VariantInfo { Id = "nvidia-legacy", Name = "NVIDIA: GTX 900 and 10-series", About = "NVIDIA's older driver is on the USB drive and works from the first start." } };
                VariantBox.ItemsSource = variants;
                VariantBox.SelectedIndex = 0;
                ShowVersions(variants, "NVIDIA GeForce GTX 960M", "nvidia-legacy");
                StartNext.IsEnabled = true;
                Show(0);
            }
            else if (step == 1)
            {
                manifest = new Manifest { total_bytes = 7500000000 };
                DriveIntro.Text = "Reimei is a 7.5 GB download. Everything on the drive you choose will be erased.";
                DriveList.ItemsSource = new List<UsbDrive> {
                    new UsbDrive { Number = 2, Size = 32010928128, Bus = "USB", Name = "SanDisk Ultra USB 3.0", Letters = "E:" },
                    new UsbDrive { Number = 3, Size = 240057409536, Bus = "USB", Name = "ASMT 2115", Letters = "D:" } };
                DriveList.SelectedIndex = 0;
                EraseBox.IsChecked = true;
                Show(1);
                UpdateGo();
            }
            else if (step == 2)
            {
                WorkTitle.Text = "Downloading Reimei";
                WorkDetail.Text = "3.2 GB of 7.5 GB  ·  24.0 MB a second  ·  about 3 minutes left";
                WorkBar.Value = 0.43;
                Show(2);
            }
            else if (step == 3)
            {
                DoneNote.Text = "The download (7.5 GB) is still on this PC, so another drive can be made without downloading again.";
                Show(3);
            }
            else
            {
                Fail("The download failed: the connection was closed. Check your internet connection and try again.", "Nothing on the USB drive was changed. What was downloaded so far is kept.");
            }
        }
    }
}
