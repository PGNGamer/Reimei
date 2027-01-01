// The work behind the Reimei USB Creator: find the right version, download it,
// check it, prepare the drive and copy the files. No window code in this file.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Management;
using System.Net;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;
using System.Web.Script.Serialization;

namespace Reimei.UsbCreator
{
    public class PartInfo { public string name; public long size; public string sha256; }
    public class FileEntry { public string path; public long size; }

    /// <summary>What pack-usb.py writes: the files of one installer, and the parts that hold them.</summary>
    public class Manifest
    {
        public int format;
        public string variant;
        public string image;
        public string built;
        public string label;
        public long total_bytes;
        public string base_url;
        public List<PartInfo> parts;
        public List<FileEntry> files;
        [ScriptIgnore] public string Source;

        public string PartAddress(PartInfo p)
        {
            return string.IsNullOrEmpty(base_url) ? Remote.Sibling(Source, p.name) : base_url.TrimEnd('/') + "/" + p.name;
        }
    }

    public class VariantInfo { public string Id { get; set; } public string Name { get; set; } public string About { get; set; } public string Manifest { get; set; } }

    public class Status
    {
        public string Stage;      // download, check, prepare, copy
        public long Done, Total;
    }

    public class UserError : Exception { public UserError(string message) : base(message) { } }

    public static class Remote
    {
        /// <summary>Where the list of versions lives. To move the downloads to another server,
        /// change the addresses inside that file: the app follows them.</summary>
        public const string IndexAddress = "https://raw.githubusercontent.com/PGNGamer/Reimei/main/installer/media/index.json";

        static Remote()
        {
            ServicePointManager.SecurityProtocol |= SecurityProtocolType.Tls12;
            ServicePointManager.DefaultConnectionLimit = 8;
        }

        public static bool IsWeb(string address)
        {
            return address.StartsWith("http://", StringComparison.OrdinalIgnoreCase) || address.StartsWith("https://", StringComparison.OrdinalIgnoreCase);
        }

        public static string Sibling(string address, string name)
        {
            if (IsWeb(address)) return address.Substring(0, address.LastIndexOf('/') + 1) + name;
            return Path.Combine(Path.GetDirectoryName(Path.GetFullPath(address)), name);
        }

        public static HttpWebRequest Request(string address)
        {
            var r = (HttpWebRequest)WebRequest.Create(address);
            r.UserAgent = "ReimeiUSBCreator/1.0";
            r.Timeout = 30000;
            r.ReadWriteTimeout = 60000;
            r.AllowAutoRedirect = true;
            return r;
        }

        public static string GetText(string address)
        {
            if (!IsWeb(address)) return File.ReadAllText(address);
            using (var resp = Request(address).GetResponse())
            using (var reader = new StreamReader(resp.GetResponseStream(), Encoding.UTF8))
                return reader.ReadToEnd();
        }

        public static List<VariantInfo> GetVariants(string indexAddress)
        {
            var json = new JavaScriptSerializer { MaxJsonLength = int.MaxValue };
            var root = json.Deserialize<Dictionary<string, object>>(GetText(indexAddress));
            var list = new List<VariantInfo>();
            foreach (var pair in (Dictionary<string, object>)root["variants"])
            {
                var v = (Dictionary<string, object>)pair.Value;
                list.Add(new VariantInfo { Id = pair.Key, Name = Convert.ToString(v["name"]), About = v.ContainsKey("about") ? Convert.ToString(v["about"]) : "", Manifest = Convert.ToString(v["manifest"]) });
            }
            return list;
        }

        public static Manifest GetManifest(string address)
        {
            var json = new JavaScriptSerializer { MaxJsonLength = int.MaxValue };
            var m = json.Deserialize<Manifest>(GetText(address));
            if (m == null || m.format != 1 || m.parts == null || m.files == null || m.parts.Count == 0 || m.files.Count == 0)
                throw new UserError("The download list could not be read. You may need a newer version of this app.");
            if (m.parts.Sum(p => p.size) != m.total_bytes || m.files.Sum(f => f.size) != m.total_bytes)
                throw new UserError("The download list does not add up. Please try again later.");
            if (string.IsNullOrEmpty(m.label)) m.label = "REIMEI";
            m.Source = address;
            return m;
        }
    }

    public static class Work
    {
        public static string CacheFolder
        {
            get { return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Reimei", "USB Creator"); }
        }

        public static string Sha256Of(string file, CancellationToken stop, Action<long> read = null)
        {
            using (var sha = SHA256.Create())
            using (var f = new FileStream(file, FileMode.Open, FileAccess.Read, FileShare.Read, 1 << 20))
            {
                var buffer = new byte[1 << 20];
                int n;
                while ((n = f.Read(buffer, 0, buffer.Length)) > 0)
                {
                    stop.ThrowIfCancellationRequested();
                    sha.TransformBlock(buffer, 0, n, null, 0);
                    if (read != null) read(n);
                }
                sha.TransformFinalBlock(buffer, 0, 0);
                return BitConverter.ToString(sha.Hash).Replace("-", "").ToLowerInvariant();
            }
        }

        /// <summary>Downloads every part into the folder, continuing parts that were cut off,
        /// and checks each against the SHA-256 in the manifest.</summary>
        public static void Download(Manifest m, string folder, IProgress<Status> report, CancellationToken stop)
        {
            Directory.CreateDirectory(folder);
            long before = 0;
            foreach (var part in m.parts)
            {
                stop.ThrowIfCancellationRequested();
                var target = Path.Combine(folder, part.name);
                var partial = target + ".partial";
                long start = before;

                if (File.Exists(target) && new FileInfo(target).Length == part.size)
                {
                    report.Report(new Status { Stage = "check", Done = start, Total = m.total_bytes });
                    long seen = 0;
                    if (Sha256Of(target, stop, n => { seen += n; report.Report(new Status { Stage = "check", Done = start + seen, Total = m.total_bytes }); }) == part.sha256)
                    {
                        before += part.size;
                        continue;
                    }
                    File.Delete(target);
                }

                for (int wholeTries = 0; ; wholeTries++)
                {
                    FetchPart(m.PartAddress(part), partial, part.size, done => report.Report(new Status { Stage = "download", Done = start + done, Total = m.total_bytes }), stop);
                    long seen = 0;
                    var hash = Sha256Of(partial, stop, n => { seen += n; report.Report(new Status { Stage = "check", Done = start + seen, Total = m.total_bytes }); });
                    if (hash == part.sha256) break;
                    File.Delete(partial);
                    if (wholeTries >= 1) throw new UserError("A downloaded file was damaged twice in a row. Check your internet connection and try again.");
                }
                File.Move(partial, target);
                before += part.size;
            }
            report.Report(new Status { Stage = "download", Done = m.total_bytes, Total = m.total_bytes });
        }

        static void FetchPart(string address, string partial, long size, Action<long> done, CancellationToken stop)
        {
            if (!Remote.IsWeb(address))
            {
                File.Copy(address, partial, true);
                done(size);
                return;
            }
            int failures = 0;
            while (true)
            {
                stop.ThrowIfCancellationRequested();
                long have = File.Exists(partial) ? new FileInfo(partial).Length : 0;
                if (have > size) { File.Delete(partial); have = 0; }
                if (have == size) return;
                try
                {
                    var req = Remote.Request(address);
                    if (have > 0) req.AddRange(have);
                    using (var resp = (HttpWebResponse)req.GetResponse())
                    {
                        bool continued = resp.StatusCode == HttpStatusCode.PartialContent;
                        if (!continued) have = 0;
                        using (var input = resp.GetResponseStream())
                        using (var output = new FileStream(partial, continued ? FileMode.Append : FileMode.Create, FileAccess.Write, FileShare.None, 1 << 20))
                        {
                            var buffer = new byte[1 << 18];
                            int n;
                            while ((n = input.Read(buffer, 0, buffer.Length)) > 0)
                            {
                                stop.ThrowIfCancellationRequested();
                                output.Write(buffer, 0, n);
                                have += n;
                                failures = 0;
                                done(have);
                            }
                        }
                    }
                    if (have < size && ++failures > 8) throw new UserError("The download keeps stopping early. Check your internet connection and try again.");
                }
                catch (OperationCanceledException) { throw; }
                catch (UserError) { throw; }
                catch (Exception e) when (e is WebException || e is IOException)
                {
                    var web = e as WebException;
                    var status = web != null && web.Response is HttpWebResponse ? (int)((HttpWebResponse)web.Response).StatusCode : 0;
                    if (status == 404) throw new UserError("This version of Reimei is not available for download yet.");
                    if (status == 416) { File.Delete(partial); continue; }
                    if (++failures > 8) throw new UserError("The download failed: " + e.Message + " Check your internet connection and try again.");
                    Thread.Sleep(3000);
                }
            }
        }

        /// <summary>Copies the installer's files out of the downloaded parts onto the drive.</summary>
        public static void CopyFiles(Manifest m, string folder, string driveRoot, IProgress<Status> report, CancellationToken stop)
        {
            var root = Path.GetFullPath(driveRoot);
            if (!root.EndsWith("\\")) root += "\\";
            using (var parts = new PartsReader(m.parts.Select(p => Path.Combine(folder, p.name)).ToList()))
            {
                var buffer = new byte[1 << 20];
                long done = 0;
                foreach (var file in m.files)
                {
                    stop.ThrowIfCancellationRequested();
                    var relative = file.path.Replace('/', '\\');
                    var target = Path.GetFullPath(Path.Combine(root, relative));
                    if (file.path.StartsWith("/") || file.path.Contains("..") || file.path.Contains(":") || !target.StartsWith(root, StringComparison.OrdinalIgnoreCase))
                        throw new UserError("The download list names a file outside the drive. Nothing more was written.");
                    Directory.CreateDirectory(Path.GetDirectoryName(target));
                    using (var output = new FileStream(target, FileMode.Create, FileAccess.Write, FileShare.None, 1 << 20))
                    {
                        long left = file.size;
                        while (left > 0)
                        {
                            stop.ThrowIfCancellationRequested();
                            int n = parts.Read(buffer, 0, (int)Math.Min(buffer.Length, left));
                            if (n <= 0) throw new UserError("The downloaded files ended too early. Delete the download and try again.");
                            output.Write(buffer, 0, n);
                            left -= n;
                            done += n;
                            report.Report(new Status { Stage = "copy", Done = done, Total = m.total_bytes });
                        }
                        output.Flush(true);
                    }
                }
            }
        }

        public static void DeleteDownloads()
        {
            try { if (Directory.Exists(CacheFolder)) Directory.Delete(CacheFolder, true); } catch { }
        }
    }

    /// <summary>Reads several files as one long stream, one after another.</summary>
    public sealed class PartsReader : IDisposable
    {
        readonly List<string> files;
        int index = -1;
        FileStream current;

        public PartsReader(List<string> files) { this.files = files; }

        public int Read(byte[] buffer, int offset, int count)
        {
            while (true)
            {
                if (current == null)
                {
                    if (++index >= files.Count) return 0;
                    current = new FileStream(files[index], FileMode.Open, FileAccess.Read, FileShare.Read, 1 << 20, FileOptions.SequentialScan);
                }
                int n = current.Read(buffer, offset, count);
                if (n > 0) return n;
                current.Dispose();
                current = null;
            }
        }

        public void Dispose() { if (current != null) current.Dispose(); }
    }

    public class UsbDrive
    {
        public int Number;
        public long Size;
        public string Bus;
        public string Name;
        public string Letters;

        public string SizeText { get { return Fmt.Size(Size); } }
        public string Title { get { return string.IsNullOrWhiteSpace(Name) ? "USB drive" : Name.Trim(); } }
        public string Detail
        {
            get { return (string.IsNullOrEmpty(Letters) ? "No drive letter" : "Drive " + Letters) + "  ·  " + (Bus == "SD" ? "Memory card" : "USB"); }
        }
    }

    public static class Drives
    {
        /// <summary>Runs a PowerShell script and returns what it printed. Windows' own storage
        /// commands do the listing, erasing and formatting; they are the supported way to do it.</summary>
        public static string PowerShell(string script, out int exitCode)
        {
            var full = "$ErrorActionPreference='Stop'; $ProgressPreference='SilentlyContinue'\ntry {\n" + script + "\n} catch { Write-Output ('ERROR=' + $_.Exception.Message); exit 1 }";
            var info = new ProcessStartInfo
            {
                FileName = Path.Combine(Environment.SystemDirectory, "WindowsPowerShell\\v1.0\\powershell.exe"),
                Arguments = "-NoProfile -NonInteractive -ExecutionPolicy Bypass -EncodedCommand " + Convert.ToBase64String(Encoding.Unicode.GetBytes(full)),
                UseShellExecute = false,
                CreateNoWindow = true,
                RedirectStandardOutput = true,
                RedirectStandardError = true,
            };
            using (var p = Process.Start(info))
            {
                p.ErrorDataReceived += (s, e) => { };
                p.BeginErrorReadLine();
                var output = p.StandardOutput.ReadToEnd();
                p.WaitForExit();
                exitCode = p.ExitCode;
                return output;
            }
        }

        static string ErrorIn(string output)
        {
            var line = output.Split('\n').Select(l => l.Trim()).LastOrDefault(l => l.StartsWith("ERROR="));
            return line == null ? output.Trim() : line.Substring(6);
        }

        /// <summary>USB drives and memory cards. Never the drive Windows runs from.
        /// anyBus is for the automatic test, which writes to a virtual disk.</summary>
        public static List<UsbDrive> List(bool anyBus = false)
        {
            var script =
                "Get-Disk | Where-Object { -not $_.IsSystem -and -not $_.IsBoot" + (anyBus ? "" : " -and ($_.BusType -eq 'USB' -or $_.BusType -eq 'SD')") + " } | ForEach-Object {\n" +
                "  $letters = (Get-Partition -DiskNumber $_.Number -ErrorAction SilentlyContinue | Where-Object { [int]$_.DriveLetter -gt 32 } | ForEach-Object { \"$($_.DriveLetter):\" }) -join ' '\n" +
                "  \"DISK|$($_.Number)|$($_.Size)|$($_.BusType)|$(($_.FriendlyName -replace '\\|',' '))|$letters\"\n" +
                "}";
            int code;
            var output = PowerShell(script, out code);
            if (code != 0) throw new UserError("Windows could not list the drives: " + ErrorIn(output));
            var list = new List<UsbDrive>();
            foreach (var line in output.Split('\n'))
            {
                var f = line.Trim().Split('|');
                if (f.Length < 6 || f[0] != "DISK") continue;
                list.Add(new UsbDrive { Number = int.Parse(f[1]), Size = long.Parse(f[2]), Bus = f[3], Name = f[4], Letters = f[5] });
            }
            return list;
        }

        /// <summary>Erases the drive and makes one FAT32 partition on it. Returns its root, like "E:\".
        /// FAT32 is what every PC's start-up firmware can read; Windows formats it up to 32 GB,
        /// so on a larger drive the partition is 31 GB and the rest stays empty.</summary>
        public static string Prepare(int number, string label)
        {
            if (!Regex.IsMatch(label, "^[A-Z0-9_]{1,11}$")) throw new UserError("The drive label in the download list is not valid.");
            var script =
                "$n = " + number + "\n" +
                "$d = Get-Disk -Number $n\n" +
                "if ($d.IsSystem -or $d.IsBoot) { throw 'This is the drive Windows runs from.' }\n" +
                "$shell = Get-Service ShellHWDetection -ErrorAction SilentlyContinue\n" +
                "$restart = $shell -and $shell.Status -eq 'Running'\n" +
                "if ($restart) { Stop-Service ShellHWDetection -Force -ErrorAction SilentlyContinue }\n" +
                "try {\n" +
                "  if ($d.IsOffline) { Set-Disk -Number $n -IsOffline $false }\n" +
                "  if ($d.IsReadOnly) { Set-Disk -Number $n -IsReadOnly $false }\n" +
                "  if ($d.PartitionStyle -ne 'RAW') { Clear-Disk -Number $n -RemoveData -RemoveOEM -Confirm:$false }\n" +
                "  $d = Get-Disk -Number $n\n" +
                "  if ($d.PartitionStyle -eq 'RAW') { Initialize-Disk -Number $n -PartitionStyle MBR }\n" +
                "  elseif ($d.PartitionStyle -ne 'MBR') { Set-Disk -Number $n -PartitionStyle MBR }\n" +
                "  $d = Get-Disk -Number $n\n" +
                "  if ($d.Size -gt 32GB) { $p = New-Partition -DiskNumber $n -Size 31GB -IsActive }\n" +
                "  else { $p = New-Partition -DiskNumber $n -UseMaximumSize -IsActive }\n" +
                "  Format-Volume -Partition $p -FileSystem FAT32 -NewFileSystemLabel '" + label + "' -Confirm:$false | Out-Null\n" +
                "  $letter = (Get-Partition -DiskNumber $n -PartitionNumber $p.PartitionNumber).DriveLetter\n" +
                "  if ([int]$letter -le 32) {\n" +
                "    Add-PartitionAccessPath -DiskNumber $n -PartitionNumber $p.PartitionNumber -AssignDriveLetter\n" +
                "    for ($i = 0; $i -lt 20 -and [int]$letter -le 32; $i++) { Start-Sleep -Milliseconds 500; $letter = (Get-Partition -DiskNumber $n -PartitionNumber $p.PartitionNumber).DriveLetter }\n" +
                "  }\n" +
                "  if ([int]$letter -le 32) { throw 'Windows did not give the drive a letter.' }\n" +
                "  Write-Output \"LETTER=$letter\"\n" +
                "} finally { if ($restart) { Start-Service ShellHWDetection -ErrorAction SilentlyContinue } }";
            int code;
            var output = PowerShell(script, out code);
            var found = output.Split('\n').Select(l => l.Trim()).LastOrDefault(l => l.StartsWith("LETTER="));
            if (code != 0 || found == null || found.Length < 8)
                throw new UserError("Windows could not prepare the drive: " + ErrorIn(output));
            return found.Substring(7, 1) + ":\\";
        }
    }

    public static class Graphics
    {
        public static List<string> Names()
        {
            var names = new List<string>();
            try
            {
                using (var search = new ManagementObjectSearcher("SELECT Name FROM Win32_VideoController"))
                    foreach (ManagementObject o in search.Get())
                    {
                        var name = Convert.ToString(o["Name"]);
                        if (!string.IsNullOrWhiteSpace(name)) names.Add(name.Trim());
                    }
            }
            catch { }
            return names;
        }

        /// <summary>Which Reimei version suits these graphics cards.
        /// RTX and GTX 16-series use NVIDIA's newer driver; older GeForce cards
        /// (GTX 900 and 10 series) need the older one; everything else needs neither.</summary>
        public static string Variant(IEnumerable<string> names, out string card)
        {
            card = null;
            string result = "amd-intel";
            foreach (var name in names)
            {
                if (!Regex.IsMatch(name, "nvidia|geforce|quadro", RegexOptions.IgnoreCase)) { if (card == null) card = name; continue; }
                card = name;
                bool newer = Regex.IsMatch(name, @"\bRTX\b|GTX\s*16\d\d|\bT\d{3,4}\b|\bTITAN RTX\b", RegexOptions.IgnoreCase);
                if (newer) return "nvidia";
                result = "nvidia-legacy";
            }
            if (result == "nvidia-legacy") card = names.First(n => Regex.IsMatch(n, "nvidia|geforce|quadro", RegexOptions.IgnoreCase));
            return result;
        }
    }

    public static class Fmt
    {
        public static string Size(long bytes)
        {
            double gb = bytes / 1e9;
            if (gb >= 10) return Math.Round(gb).ToString("0") + " GB";
            if (gb >= 1) return gb.ToString("0.0") + " GB";
            return Math.Round(bytes / 1e6).ToString("0") + " MB";
        }
    }
}
