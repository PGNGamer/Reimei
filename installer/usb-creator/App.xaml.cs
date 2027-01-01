using System;
using System.IO;
using System.Linq;
using System.Threading;
using System.Windows;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Threading;

namespace Reimei.UsbCreator
{
    public partial class App : Application
    {
        protected override void OnStartup(StartupEventArgs e)
        {
            base.OnStartup(e);
            var a = e.Args;
            try
            {
                // For the automatic test on GitHub: the whole job with no window, onto a given disk.
                if (a.Length == 4 && a[0] == "--write-test") { Shutdown(WriteTest(a[1], int.Parse(a[2]), a[3])); return; }
                // For the automatic test: a picture of every screen, with example content.
                if (a.Length == 2 && a[0] == "--render") { Render(a[1]); return; }
            }
            catch (Exception ex)
            {
                try { File.AppendAllText("reimei-usb-creator-error.txt", ex + Environment.NewLine); } catch { }
                Shutdown(2);
                return;
            }
            string index = Remote.IndexAddress;
            if (a.Length == 2 && a[0] == "--index") index = a[1];
            var window = new MainWindow(index, false);
            window.Closed += (s, x) => Shutdown(0);
            window.Show();
        }

        class Quiet : IProgress<Status> { public void Report(Status value) { } }

        static int WriteTest(string manifestAddress, int disk, string log)
        {
            var lines = new System.Collections.Generic.List<string>();
            int code = 1;
            try
            {
                var none = CancellationToken.None;
                var m = Remote.GetManifest(manifestAddress);
                lines.Add("manifest: " + m.files.Count + " files, " + m.parts.Count + " parts, " + m.total_bytes + " bytes");
                var cache = Path.Combine(Path.GetTempPath(), "reimei-usb-test-" + Guid.NewGuid().ToString("N"));
                Work.Download(m, cache, new Quiet(), none);
                lines.Add("download: ok");
                if (m.parts[0].size < 64 * 1024 * 1024)
                {
                    // cut one part short, as a broken download would leave it, and fetch again
                    var first = Path.Combine(cache, m.parts[0].name);
                    var bytes = File.ReadAllBytes(first);
                    File.Delete(first);
                    File.WriteAllBytes(first + ".partial", bytes.Take(bytes.Length / 2).ToArray());
                    Work.Download(m, cache, new Quiet(), none);
                    lines.Add("download again after a cut-off part: ok");
                    // damage a finished part: it must be noticed and fetched again
                    bytes[0] ^= 0xFF;
                    File.WriteAllBytes(first, bytes);
                    Work.Download(m, cache, new Quiet(), none);
                    lines.Add("damaged part replaced: " + (Work.Sha256Of(first, none) == m.parts[0].sha256 ? "ok" : "NO"));
                }
                lines.Add("usb drives seen (must not include the test disk): " + string.Join(",", Drives.List().Select(d => d.Number)));
                lines.Add("all candidate disks: " + string.Join(",", Drives.List(true).Select(d => d.Number + "=" + d.Bus)));
                if (Drives.List().Any(d => d.Number == disk)) throw new Exception("the test disk was listed as a USB drive");
                if (!Drives.List(true).Any(d => d.Number == disk)) throw new Exception("the test disk was not found");
                var root = Drives.Prepare(disk, m.label);
                lines.Add("prepared: " + root);
                Work.CopyFiles(m, cache, root, new Quiet(), none);
                lines.Add("copied: ok");
                lines.Add("ROOT=" + root);
                string card;
                lines.Add("graphics here: " + string.Join("; ", Graphics.Names()) + " -> " + Graphics.Variant(Graphics.Names(), out card));
                foreach (var probe in new[] { "NVIDIA GeForce GTX 960M|nvidia-legacy", "Intel(R) HD Graphics 530|amd-intel", "NVIDIA GeForce RTX 5080|nvidia", "NVIDIA GeForce GTX 1660 Ti|nvidia", "NVIDIA GeForce GTX 1060 6GB|nvidia-legacy", "AMD Radeon RX 550|amd-intel" })
                {
                    var f = probe.Split('|');
                    var got = Graphics.Variant(new[] { "Intel(R) HD Graphics 530", f[0] }, out card);
                    lines.Add("pick " + f[0] + " -> " + got + (got == f[1] ? " ok" : " WRONG"));
                    if (got != f[1]) throw new Exception("wrong version picked for " + f[0]);
                }
                try { Directory.Delete(cache, true); } catch { }
                code = 0;
            }
            catch (Exception ex) { lines.Add("FAILED: " + ex); }
            File.WriteAllLines(log, lines);
            return code;
        }

        void Render(string folder)
        {
            Directory.CreateDirectory(folder);
            var window = new MainWindow(Remote.IndexAddress, true);
            window.Show();
            int step = 0;
            var timer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(700) };
            timer.Tick += (s, x) =>
            {
                try
                {
                    if (step > 0)
                    {
                        var root = (FrameworkElement)window.Content;
                        var bitmap = new RenderTargetBitmap((int)root.ActualWidth, (int)root.ActualHeight, 96, 96, PixelFormats.Pbgra32);
                        bitmap.Render(root);
                        var png = new PngBitmapEncoder();
                        png.Frames.Add(BitmapFrame.Create(bitmap));
                        using (var f = File.Create(Path.Combine(folder, "screen-" + step + ".png"))) png.Save(f);
                    }
                    if (step == 5) { timer.Stop(); Shutdown(0); return; }
                    window.Demo(step);
                    step++;
                }
                catch (Exception ex)
                {
                    File.WriteAllText(Path.Combine(folder, "error.txt"), ex.ToString());
                    timer.Stop();
                    Shutdown(2);
                }
            };
            timer.Start();
        }
    }
}
