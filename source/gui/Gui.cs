// Mod Profiler by Robbier2713, https://github.com/Robbier2713/mod-profiler (made with the help of AI). Keep this credit in copies and changed versions.
// The window for Mod Profiler. It starts mod-profiler.exe, shows how far it is, and shows its reports. It measures nothing itself.
// Build it with build.cmd. Extra arguments are passed on to mod-profiler.exe (for a test on the dummy game: exe=<name> anywindow).
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Interop;
using System.Windows.Markup;

[assembly: AssemblyTitle("Mod Profiler")]

public class Tile { public string Label { get; set; } public string Value { get; set; } public string Note { get; set; } }

public class Row
{
    public string Name { get; set; } public string Value { get; set; } public string Extra { get; set; } public string Tip { get; set; }
    public double Bar { get; set; } public double Amount;
}

// One table of a report. Only its first rows are shown until the user asks for all.
public class Section : INotifyPropertyChanged
{
    public const int First = 6;
    public string Title { get; set; } public string About { get; set; }
    public List<Row> All = new List<Row>(); bool open;
    public IEnumerable<Row> Rows { get { return open ? All : All.Take(First).ToList(); } }
    public string MoreText { get { return open ? "Show fewer" : "Show all " + All.Count; } }
    public Visibility MoreShown { get { return All.Count > First ? Visibility.Visible : Visibility.Collapsed; } }
    public event PropertyChangedEventHandler PropertyChanged;
    public void Toggle() { open = !open; if (PropertyChanged != null) { PropertyChanged(this, new PropertyChangedEventArgs("Rows")); PropertyChanged(this, new PropertyChangedEventArgs("MoreText")); } }
}

public class Report
{
    static readonly CultureInfo Inv = CultureInfo.InvariantCulture;
    public string Path, Raw, Fps, Frame, Low, High, Seconds, Quiet = "", Checks = "";
    public string Title { get; set; } public string Sub { get; set; }
    public DateTime Time;
    public List<string> Notes = new List<string>(), Skipped = new List<string>();
    public List<Section> Sections = new List<Section>();

    static double Num(string s) { double d; return double.TryParse(s, NumberStyles.Float, Inv, out d) ? d : 0; }
    static string Show(double d, string unit) { return d.ToString(d >= 0.995 || d == 0 ? "0.0" : "0.00", Inv) + unit; }

    public Report(string path)
    {
        Path = path; Raw = File.ReadAllText(path); Time = File.GetLastWriteTime(path);
        string stem = System.IO.Path.GetFileNameWithoutExtension(path); DateTime at;
        bool stamped = DateTime.TryParseExact(stem, "yyyy-MM-dd_HH-mm-ss", Inv, DateTimeStyles.None, out at); if (stamped) Time = at;
        string when = Time.ToString("d MMM yyyy, HH:mm", Inv); Title = stamped ? when : stem;

        Section vise = new Section { Title = "VISE mods", About = "How long each one holds up the game's script step, by VISE's own clock. This is the most reliable figure for these mods." };
        Section hook = new Section { Title = "ViceHook mods", About = "How long each one's script takes per frame." };
        Section cost = new Section { Title = "All mods, by sampling", About = "Processor time on the game's own threads per frame. This is a rough figure: for a mod that is also in a table above, use that one. Waiting is listed apart, because it is often just a thread with nothing to do." };
        Section back = new Section { Title = "Background work", About = "Threads the mods run next to the game, in % of one processor core. This rarely slows the game." };
        Section thread = new Section { Title = "Busiest threads", About = "% of the time each thread was working, the game's own included." };
        string part = "", pct = "";
        foreach (string line in Raw.Replace("\r", "").Split('\n'))
        {
            Match m;
            if (line.StartsWith("NOTE: ")) { Notes.Add(char.ToUpper(line[6]) + line.Substring(7)); continue; }
            if (line.StartsWith("Skipped ")) { Skipped.Add(line); continue; }
            if (line.StartsWith("MOD PROFILER")) { m = Regex.Match(line, @"([\d.]+) s measured"); Seconds = m.Groups[1].Value; continue; }
            if (line.StartsWith("Frame rate:"))
            {
                m = Regex.Match(line, @"([\d.]+) fps on average, ([\d.]+) ms per real frame \(lowest reading ([\d.]+), highest ([\d.]+)");
                if (m.Success) { Fps = m.Groups[1].Value; Frame = m.Groups[2].Value; Low = m.Groups[3].Value; High = m.Groups[4].Value; }
                continue;
            }
            if (line.StartsWith("VICEHOOK MODS")) { part = "hook"; continue; }
            if (line.StartsWith("HOW LONG EACH VISE")) { part = "vise"; continue; }
            if (line.StartsWith("COST ON THE GAME")) { part = "cost"; if (line.Contains("% of the time")) { pct = "%"; cost.About = cost.About.Replace("per frame", "in % of the time, because the frame rate was not found"); } continue; }
            if (line.StartsWith("MODS' OWN BACKGROUND")) { part = "back"; continue; }
            if (line.StartsWith("BUSIEST THREADS")) { part = "thread"; continue; }
            if (line.StartsWith("Not seen doing anything:")) { Quiet = line; part = ""; continue; }
            if (line.StartsWith("Checks:")) { Checks = line; continue; }
            if (line.StartsWith("The first mod to ask")) { Notes.Add(line); continue; }
            if (line.Trim() == "" || line.StartsWith("mod  ")) continue;
            if (part == "hook")
            {
                m = Regex.Match(line, @"^all together\s+([\d.]+)$"); if (m.Success) { hook.About = "How long each one's script takes per frame. All together: " + Show(Num(m.Groups[1].Value), " ms") + "."; continue; }
                m = Regex.Match(line, @"^(.+?)\s+([\d.]+)\s+([\d.]+)$"); if (!m.Success) continue;
                Add(hook, m, 2, " ms", "longest " + m.Groups[3].Value + " ms", "Longest single run: " + m.Groups[3].Value + " ms");
            }
            else if (part == "vise")
            {
                m = Regex.Match(line, @"^(.+?)\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)%$"); if (!m.Success) continue;
                Add(vise, m, 2, " ms", "longest " + m.Groups[3].Value + " ms", "Longest step: " + m.Groups[3].Value + " ms\nSteps over 8 ms: " + m.Groups[4].Value + "%");
            }
            else if (part == "cost")
            {
                m = Regex.Match(line, @"^(.+?)\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)\s\s\s(.*)$"); if (!m.Success) continue;
                double wait = Num(m.Groups[4].Value); string u = pct == "" ? " ms" : "%";
                Add(cost, m, 3, u, wait >= 0.05 ? "+ " + Show(wait, u) + " waiting" : "", "Working: " + m.Groups[3].Value + u + "\nWaiting: " + m.Groups[4].Value + u + "\nMostly: " + m.Groups[5].Value);
            }
            else if (part == "back" || part == "thread")
            {
                m = Regex.Match(line, @"^(.+?)\s+([\d.]+)$"); if (m.Success) Add(part == "back" ? back : thread, m, 2, "%", "", null);
            }
        }
        cost.All = cost.All.OrderByDescending(r => r.Amount).ToList();
        // The three tables in ms share one scale, so a long bar means the same in each of them.
        List<Section> ms = pct == "" ? new List<Section> { vise, hook, cost } : new List<Section> { vise, hook };
        Scale(ms); Scale(new List<Section> { back }); Scale(new List<Section> { thread }); if (pct != "") Scale(new List<Section> { cost });
        bool none = vise.All.Count + hook.All.Count + cost.All.Count + back.All.Count == 0;
        if (none && !Notes.Any(n => n.Contains("no mods"))) Notes.Insert(0, "No mods show up in this report, so it says nothing about them.");
        foreach (Section s in new[] { vise, hook, cost, back, thread }) if (s.All.Count > 0) Sections.Add(s);
        Sub = (stamped ? "" : when + "  ·  ") + (Fps != null ? Fps + " fps" : "fps unknown") + (none ? "  ·  no mods seen" : "");
    }

    static void Add(Section s, Match m, int value, string unit, string extra, string tip)
    {
        double d = Num(m.Groups[value].Value); string name = m.Groups[1].Value;
        s.All.Add(new Row { Name = name, Amount = d, Value = Show(d, unit), Extra = extra, Tip = name + (tip == null ? "" : "\n" + tip) });
    }
    static void Scale(List<Section> list)
    {
        double max = list.SelectMany(s => s.All).Select(r => r.Amount).DefaultIfEmpty(0).Max();
        foreach (Row r in list.SelectMany(s => s.All)) r.Bar = max <= 0 || r.Amount <= 0 ? 0 : Math.Max(2, r.Amount / max * 220);
    }
}

public class Gui
{
    [DllImport("dwmapi.dll")] static extern int DwmSetWindowAttribute(IntPtr w, int what, ref int value, int size);
    static readonly CultureInfo Inv = CultureInfo.InvariantCulture;
    readonly string home = AppDomain.CurrentDomain.BaseDirectory, dir; readonly string[] extra;
    readonly Window win; Process run; string outFile, said = ""; bool stopping, raw, heard; List<string> known = new List<string>();
    T Get<T>(string n) where T : class { return (T)win.FindName(n); }

    [STAThread] public static void Main(string[] args)
    {
        try { Gui g = new Gui(args); new Application().Run(g.win); }
        catch (Exception e) { MessageBox.Show(e.Message, "Mod Profiler", MessageBoxButton.OK, MessageBoxImage.Error); }
    }

    Gui(string[] args)
    {
        extra = args; dir = Path.Combine(home, "reports"); Directory.CreateDirectory(dir);
        win = (Window)Xaml("Window"); SetTheme(SavedTheme());
        win.SourceInitialized += delegate { int on = 1; DwmSetWindowAttribute(new WindowInteropHelper(win).Handle, 20, ref on, 4); TitleBar(); };
        foreach (RadioButton b in Get<Panel>("Themes").Children) { RadioButton x = b; x.IsChecked = (string)x.Tag == theme; x.Checked += delegate { SetTheme((string)x.Tag); try { File.WriteAllText(ThemeFile, theme); } catch (Exception) { } }; }
        Get<Button>("Go").Click += delegate { if (run == null) Start(); else Stop(); };
        Get<Button>("Folder").Click += delegate { Process.Start("explorer.exe", "\"" + dir + "\""); };
        Get<Button>("Raw").Click += delegate { raw = !raw; ShowRaw(); };
        Get<ItemsControl>("Sections").AddHandler(Button.ClickEvent, new RoutedEventHandler((o, e) => { Button b = e.OriginalSource as Button; Section s = b == null ? null : b.Tag as Section; if (s != null) s.Toggle(); }));
        Get<ListBox>("Reports").SelectionChanged += delegate { ShowReport(Get<ListBox>("Reports").SelectedItem as Report); };
        win.SizeChanged += delegate { Get<ContentControl>("Top").Visibility = win.ActualHeight < 710 ? Visibility.Collapsed : Visibility.Visible; }; // a low window needs the room for the list of reports
        win.Activated += delegate { if (run == null) Refresh(null); }; // also shows reports that profile.cmd made
        win.Closing += delegate { if (run != null) Stop(); }; // the profiler then finishes by itself
        Say("Ready", "Press Start, then go to the game and play normally. You can also press Start before you start the game.");
        Refresh(null);
    }

    // A theme is a XAML file with the colours and the banner. To add one: put the file next to Window.xaml, name it in build.cmd, and
    // give it a button in the panel "Themes" with the file's name as Tag. The choice is kept in theme.txt next to the program.
    string theme; string ThemeFile { get { return Path.Combine(home, "theme.txt"); } }
    static object Xaml(string name) { using (Stream s = Assembly.GetExecutingAssembly().GetManifestResourceStream(name + ".xaml")) return s == null ? null : XamlReader.Load(s); }
    string SavedTheme() { string t = ""; try { if (File.Exists(ThemeFile)) t = File.ReadAllText(ThemeFile).Trim(); } catch (Exception) { } return Get<Panel>("Themes").Children.Cast<RadioButton>().Any(b => (string)b.Tag == t) ? t : "Vice"; }
    void SetTheme(string name)
    {
        if (name == theme) return; theme = name; ResourceDictionary d = (ResourceDictionary)Xaml(name);
        win.Resources.MergedDictionaries.Clear(); win.Resources.MergedDictionaries.Add(d); TitleBar();
    }
    // Windows 11 can colour the title bar; older versions ignore this. Without "Caption" in the theme it stays Windows' own colour.
    void TitleBar()
    {
        IntPtr h = new WindowInteropHelper(win).Handle; if (h == IntPtr.Zero) return;
        object o = win.TryFindResource("Caption"); int c = -1; if (o is System.Windows.Media.Color) { System.Windows.Media.Color k = (System.Windows.Media.Color)o; c = k.R | k.G << 8 | k.B << 16; }
        DwmSetWindowAttribute(h, 35, ref c, 4);
    }

    void Say(string state, string hint) { Get<TextBlock>("State").Text = state; TextBlock h = Get<TextBlock>("Hint"); h.Text = hint; h.Visibility = hint == "" ? Visibility.Collapsed : Visibility.Visible; }

    void Start()
    {
        string exe = Path.Combine(home, "mod-profiler.exe"); if (!File.Exists(exe)) { Say("mod-profiler.exe is missing", "It has to be in the same folder as this window's program."); return; }
        string secs = Get<RadioButton>("S30").IsChecked == true ? "30" : Get<RadioButton>("S120").IsChecked == true ? "120" : "60";
        outFile = Path.Combine(dir, DateTime.Now.ToString("yyyy-MM-dd_HH-mm-ss", Inv) + ".txt"); said = ""; stopping = false; heard = false;
        List<string> a = new List<string> { secs, "gui", "log=" + Path.GetFullPath(Path.Combine(home, @"..\native\logs")), "out=" + outFile }; a.AddRange(extra);
        ProcessStartInfo i = new ProcessStartInfo(exe, string.Join(" ", a.Select(x => "\"" + x + "\""))) { UseShellExecute = false, CreateNoWindow = true, RedirectStandardInput = true, RedirectStandardOutput = true, StandardOutputEncoding = System.Text.Encoding.UTF8, WorkingDirectory = home };
        Process p;
        try { p = Process.Start(i); } catch (Exception e) { Say("The profiler didn't start", e.Message); return; }
        run = p; Buttons(); Bar(0); Say("Starting", "");
        p.OutputDataReceived += (o, e) => { if (e.Data != null) win.Dispatcher.BeginInvoke(new Action(() => Heard(e.Data))); };
        p.BeginOutputReadLine();
        Task.Factory.StartNew(() => { p.WaitForExit(); win.Dispatcher.BeginInvoke(new Action(Finished)); });
    }

    // Closing its input asks the profiler to stop. It is never ended by force: it could be holding one of the game's threads just then.
    void Stop() { if (stopping) return; stopping = true; Buttons(); Say("Stopping", ""); try { run.StandardInput.Close(); } catch (Exception) { } }

    void Buttons()
    {
        Button b = Get<Button>("Go"); b.Content = run == null ? "Start" : "Stop"; b.IsEnabled = !stopping;
        b.SetResourceReference(Button.BackgroundProperty, run == null ? "Fill" : "Raised");
        foreach (string n in new[] { "S30", "S60", "S120" }) Get<RadioButton>(n).IsEnabled = run == null;
        Get<Border>("Track").Visibility = run == null ? Visibility.Collapsed : Visibility.Visible;
    }
    void Bar(double part) { Get<Border>("Done").Width = Math.Max(0, Math.Min(1, part)) * Get<Border>("Track").ActualWidth; }

    void Heard(string line)
    {
        if (!line.StartsWith("@")) { if (line.Trim() != "" && said.Length < 4000) said += line.Trim() + "\n"; return; }
        if (stopping) return;
        string[] w = line.Substring(1).Split(' '); double done = 0, all = 1; if (w.Length > 2) { double.TryParse(w[1], NumberStyles.Float, Inv, out done); double.TryParse(w[2], NumberStyles.Float, Inv, out all); }
        string far = Math.Floor(done) + " of " + all + " s measured. "; Bar(all > 0 ? done / all : 0);
        Get<Border>("Done").Opacity = w[0] == "measure" ? 1 : 0.45; // paler while it stands still
        if (w[0] == "nogame") Say("Waiting for the game to start", "Start it as usual.");
        else if (w[0] == "mods") Say("Waiting for the mods to load", "You can keep playing.");
        else if (w[0] == "away") Say("Paused: go back to the game", far + "The bar only moves while the game is in front. A sound tells you when it's done.");
        else if (w[0] == "menu") Say("Paused until you play", far + "The bar doesn't move during menus, loading and pauses.");
        else if (w[0] == "soon") Say("Starting in a moment", far + "The first seconds after loading or a pause don't count. Keep playing.");
        else if (w[0] == "measure" && !heard) { heard = true; System.Media.SystemSounds.Asterisk.Play(); } // with one screen, this tells that it records
        if (w[0] == "measure") Say("Measuring", far + "Keep playing. A sound tells you when it's done.");
    }

    void Finished()
    {
        run.Dispose(); run = null; bool asked = stopping; stopping = false; Buttons();
        if (File.Exists(outFile)) { Say(asked ? "Stopped" : "Done", "The report is on the right."); Refresh(outFile); if (!asked) System.Media.SystemSounds.Exclamation.Play(); return; }
        string[] lines = said.Split(new[] { '\n' }, StringSplitOptions.RemoveEmptyEntries); string last = lines.Length > 0 ? lines[lines.Length - 1] : "The profiler stopped without a report.";
        Say(asked ? "Stopped" : "No report", asked && last == "Stopped." ? "Nothing was measured, so there is no report." : last);
        if (!asked) System.Media.SystemSounds.Hand.Play();
    }

    void Refresh(string select)
    {
        ListBox list = Get<ListBox>("Reports"); List<string> now = Directory.GetFiles(dir, "*.txt").Select(f => f + "|" + File.GetLastWriteTimeUtc(f).Ticks).OrderBy(f => f).ToList();
        if (select == null && known.SequenceEqual(now) && list.ItemsSource != null) return; known = now;
        Report was = list.SelectedItem as Report; if (select == null && was != null) select = was.Path;
        List<Report> all = new List<Report>();
        foreach (string f in Directory.GetFiles(dir, "*.txt")) { try { Report r = new Report(f); if (r.Raw.StartsWith("MOD PROFILER")) all.Add(r); } catch (IOException) { } }
        all = all.OrderByDescending(r => r.Time).ToList(); list.ItemsSource = all;
        list.SelectedItem = all.FirstOrDefault(r => r.Path == select) ?? all.FirstOrDefault();
        Get<TextBlock>("Empty").Visibility = all.Count == 0 ? Visibility.Visible : Visibility.Collapsed; Get<StackPanel>("Body").Visibility = all.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
    }

    void ShowReport(Report r)
    {
        if (r == null) return;
        Get<TextBlock>("Head").Text = r.Title;
        List<Tile> t = new List<Tile>();
        t.Add(new Tile { Label = "Frame rate", Value = r.Fps == null ? "unknown" : r.Fps + " fps", Note = r.Fps == null ? "not found in the game's log" : "between " + r.Low + " and " + r.High });
        if (r.Frame != null) t.Add(new Tile { Label = "Time per frame", Value = r.Frame + " ms", Note = "generated frames not counted" });
        t.Add(new Tile { Label = "Measured", Value = (r.Seconds ?? "?") + " s", Note = "of play" });
        Get<ItemsControl>("Tiles").ItemsSource = t; Get<ItemsControl>("Notes").ItemsSource = r.Notes; Get<ItemsControl>("Sections").ItemsSource = r.Sections;
        Get<TextBlock>("Foot").Text = string.Join("\n", r.Skipped.Concat(new[] { r.Quiet, r.Checks }).Where(x => x != ""));
        Get<TextBox>("Text").Text = r.Raw; Get<ScrollViewer>("Page").ScrollToTop();
    }

    void ShowRaw()
    {
        Get<StackPanel>("Nice").Visibility = raw ? Visibility.Collapsed : Visibility.Visible; Get<Border>("TextCard").Visibility = raw ? Visibility.Visible : Visibility.Collapsed;
        Get<Button>("Raw").Content = raw ? "Show as tables" : "Show as text";
    }
}
