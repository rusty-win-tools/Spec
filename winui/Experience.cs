using System.Text.Json;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.ApplicationModel.DataTransfer;
using Windows.Foundation;
using Windows.System;

namespace RustyPreview;

public sealed partial class MainWindow
{
    private sealed record SourceImage(string Name, int Width, int Height, int Dpi, bool Flattened);
    private sealed record Sample(string Hex, string Rgb, int[] Color, string Coordinates);
    private sealed record Check(string Label, double Threshold, bool Passed);
    private sealed record Metric(string Label, double Pixels, double Dips);
    private sealed record Trace(bool Vertical, int? Reference, int Start, int End, string Summary, string Across, string Along,
        int Hits, int Shifted, int[][] Runs);
    private sealed record Results(Sample A, int[] Span, string Solid, Sample? B = null, double Ratio = 0,
        Check[]? Checks = null, Metric[]? Measure = null, Trace? Edge = null);
    private sealed record Loupe(string Hex, int[]?[] Cells);

    private readonly JsonSerializerOptions options = new() { PropertyNameCaseInsensitive = true };
    private readonly Grid workspace = new() { ColumnSpacing = 12 };
    private readonly Grid viewport = new() { Background = new SolidColorBrush(Colors.DarkSlateGray) };
    private readonly Canvas tiles = new() { IsHitTestVisible = false };
    private readonly ContentControl canvasFocus = new()
    {
        IsTabStop = true, UseSystemFocusVisuals = true, HorizontalContentAlignment = HorizontalAlignment.Stretch,
        VerticalContentAlignment = VerticalAlignment.Stretch
    };
    private readonly Canvas guides = new() { IsHitTestVisible = false }, loupe = new() { Width = 84, Height = 84 };
    private readonly StackPanel analysis = new() { Spacing = 9 }, rulerOptions = new(), edgeOptions = new() { Spacing = 8 };
    private readonly ProgressRing spinner = new() { Height = 40, Width = 40, IsHitTestVisible = false };
    private readonly TextBlock summary = Caption("No image • Open a file or paste a bitmap"), zoom = Caption("100%"), hover = Caption("Hover over a pixel");
    private readonly TextBlock empty = new()
    {
        Text = "Open or paste a picture\nPNG • JPEG • BMP • WebP", TextAlignment = TextAlignment.Center,
        HorizontalAlignment = HorizontalAlignment.Center, VerticalAlignment = VerticalAlignment.Center,
        Foreground = new SolidColorBrush(Colors.White), TextWrapping = TextWrapping.Wrap, IsHitTestVisible = false
    };
    private readonly ToggleButton pan = new() { Content = "Pan" }, grid = new() { Content = "Grid", IsChecked = true };
    private readonly ComboBox next = new() { ItemsSource = new[] { "Pin A", "Pin B" }, SelectedIndex = 0 };
    private readonly ComboBox direction = new() { Header = "Scan axis", ItemsSource = new[] { "Auto", "Vertical", "Horizontal" }, SelectedIndex = 0 };
    private readonly NumberBox dpi = Number("Source DPI", 96, 48, 960), tolerance = Number("Tolerance", 0, 0, 64);
    private readonly NumberBox radius = Number("Radius (px)", 8, 1, 48), jump = Number("Min jump", 24, 1, 255);
    private readonly NumberBox x = Number("X", 0, 0, 16383), y = Number("Y", 0, 0, 16383);
    private readonly SolidColorBrush primary = new(Colors.DeepSkyBlue), secondary = new(Colors.OrangeRed);
    private SourceImage? source;
    private Results? result;
    private int[]? a, b, first, hovered;
    private int[]? LastPin => next.SelectedIndex == 1 ? a ?? b : b ?? a;
    private int tool, frameRevision, readRevision, sampleRevision;
    private bool loading, rendering, sampling, panning, inspecting, fitting = true;
    private uint? pointer;
    private double scale = 1, ox, oy, startX, startY;
    private Point start;
    private int[]? pendingSample;

    private static NumberBox Number(string title, double value, double min, double max) => new()
    {
        Header = title, Value = value, Minimum = min, Maximum = max, Width = 110,
        SpinButtonPlacementMode = NumberBoxSpinButtonPlacementMode.Compact
    };

    private static int Read(NumberBox box) => double.IsFinite(box.Value)
        ? (int)Math.Round(box.Value) : throw new InvalidOperationException($"Enter {box.Header}.");

    private static TextBlock Note(string text) => new() { Text = text, TextWrapping = TextWrapping.Wrap };
    private static StackPanel Strip(params UIElement[] elements)
    {
        var bar = new StackPanel { Spacing = 8, Orientation = Orientation.Horizontal };
        foreach (var element in elements) bar.Children.Add(element);
        return bar;
    }

    private static Button Click(string text, Action action)
    {
        var b = new Button { Content = text };
        b.Click += (_, _) => action();
        return b;
    }

    private void BuildPages()
    {
        CanClosePreviewAsync = () => Task.FromResult(!loading);
        ReceivePathsAsync = ReviewImage;
        WireViewport();
        AddAccelerator(VirtualKey.S, VirtualKeyModifiers.Control | VirtualKeyModifiers.Shift,
            async () => await GuardAsync(CaptureMonitor));
        workspace.ColumnDefinitions.Add(new());
        workspace.ColumnDefinitions.Add(new() { Width = new GridLength(302) });
        var canvas = new Grid { RowSpacing = 10 };
        canvas.RowDefinitions.Add(new() { Height = GridLength.Auto });
        canvas.RowDefinitions.Add(new());
        canvas.RowDefinitions.Add(new() { Height = GridLength.Auto });
        zoom.VerticalAlignment = VerticalAlignment.Center;
        var tools = Strip(Click("Fit", Fit), Click("1:1", () => Zoom(1 / Root.XamlRoot.RasterizationScale, Center)),
            Click("−", () => Zoom(scale / 2, Center)), zoom, Click("+", () => Zoom(scale * 2, Center)), pan, grid);
        canvas.Children.Add(new ScrollViewer
        {
            Content = tools, HorizontalScrollMode = ScrollMode.Enabled,
            HorizontalScrollBarVisibility = ScrollBarVisibility.Auto, VerticalScrollMode = ScrollMode.Disabled
        });
        viewport.Children.Add(tiles);
        viewport.Children.Add(guides);
        viewport.Children.Add(empty);
        viewport.Children.Add(spinner);
        AutomationProperties.SetName(viewport, "Image • click twice or drag from pin A to pin B");
        viewport.PointerPressed += Press;
        viewport.PointerMoved += Move;
        viewport.PointerReleased += Release;
        viewport.PointerCaptureLost += (_, _) => Cancel();
        viewport.PointerCanceled += (_, _) => Cancel();
        viewport.PointerExited += (_, _) => { hovered = null; HoverOutline(); RefreshLoupe(); };
        viewport.PointerWheelChanged += (_, e) =>
        {
            if (source == null || pointer != null) return;
            var p = e.GetCurrentPoint(viewport);
            Zoom(scale * (p.Properties.MouseWheelDelta > 0 ? 1.25 : 0.8), p.Position);
            e.Handled = true;
        };
        viewport.SizeChanged += (_, e) =>
        {
            viewport.Clip = new RectangleGeometry { Rect = new Rect(0, 0, e.NewSize.Width, e.NewSize.Height) };
            if (fitting) Fit(); else RefreshFrame();
        };
        grid.Click += (_, _) => Overlay();
        canvasFocus.Content = viewport;
        Grid.SetRow(canvasFocus, 1);
        canvas.Children.Add(canvasFocus);
        Grid.SetRow(summary, 2);
        canvas.Children.Add(summary);
        workspace.Children.Add(canvas);

        AutomationProperties.SetName(next, "Next pin");
        next.SelectionChanged += (_, _) => Coordinates();
        hover.TextWrapping = TextWrapping.Wrap;
        hover.MaxWidth = 146;
        hover.VerticalAlignment = VerticalAlignment.Center;
        ToolTipService.SetToolTip(dpi, "Source DPI: 96 at 100%, 120 at 125%, 144 at 150%, 192 at 200%.");
        rulerOptions.Children.Add(Tune(tolerance, "Maximum per-channel difference from A"));
        rulerOptions.Children.Add(ActionButton("Recalculate", Inspect));
        edgeOptions.Children.Add(Tune(radius, "Search this many pixels on either side of A"));
        edgeOptions.Children.Add(Tune(jump, "Minimum change in a red, green or blue channel"));
        edgeOptions.Children.Add(Strip(direction, ActionButton("Trace", Inspect)));
        var panel = new StackPanel
        {
            Spacing = 10, Children =
            {
                Strip(loupe, hover), Strip(next, Click("Reset pins", Reset)),
                Strip(x, y), Strip(dpi, ActionButton("Set pin", SetPin)),
                Note("Click twice or drag A → B. Right-drag to pan. Use the wheel to zoom."), rulerOptions, edgeOptions, analysis
            }
        };
        var card = Card(new ScrollViewer { Content = panel });
        card.Padding = new(14);
        Grid.SetColumn(card, 1);
        workspace.Children.Add(card);
        foreach (var setting in new[] { dpi, radius, jump, tolerance })
            setting.ValueChanged += async (_, e) =>
            {
                if (loading || !double.IsFinite(e.NewValue)) return;
                if (setting == dpi) RefreshLoupe();
                if (LastPin != null) await GuardAsync(Inspect);
            };
        direction.SelectionChanged += async (_, _) => { if (!loading && LastPin != null) await GuardAsync(Inspect); };
        Page(0, "Color & contrast", "\uE790");
        Page(1, "Measure", "\uE9D5");
        Page(2, "Edge check", "\uE9A1");
    }

    private void Page(int index, string title, string glyph)
    {
        var body = new Grid();
        AddPage(title, glyph, body, () =>
        {
            if (workspace.Parent is Grid old) old.Children.Remove(workspace);
            body.Children.Add(workspace);
            tool = index;
            Display();
            Overlay();
            return Task.CompletedTask;
        }, Strip(ActionButton("Open image", OpenImage, true), ActionButton("Paste image", () => Load(new { op = "paste" })),
            ActionButton("Capture…", CaptureMonitor), ActionButton("Clear", () => Load(new { op = "clear" }, true))));
    }

    private Task CaptureMonitor() => Load(new { op = "prepare_capture", window = Hwnd.ToInt64() }, reviewMonitor: true);

    private async Task Load(object request, bool clear = false, bool reviewMonitor = false)
    {
        if (loading || pointer != null) throw new InvalidOperationException("Finish the current image operation first.");
        loading = spinner.IsActive = true;
        try
        {
            var reply = await CallAsync(request);
            if (reviewMonitor)
            {
                var confirmed = await ConfirmAsync("Capture this monitor once?",
                    $"Spec will hide briefly and capture the entire monitor containing this window ({reply.GetProperty("width")} × {reply.GetProperty("height")} px, {reply.GetProperty("dpi")} DPI). " +
                    "Close sensitive content first. The image replaces this workspace and stays in memory only.", "Capture now");
                reply = await CallAsync(new { op = "capture", confirmed });
                if (!confirmed) return;
            }
            frameRevision++;
            sampleRevision++;
            pendingSample = null;
            hovered = null;
            HoverOutline();
            tiles.Children.Clear();
            source = clear ? null : reply.Deserialize<SourceImage>(options);
            Reset();
            empty.Visibility = ShowIf(source == null);
            loupe.Children.Clear();
            hover.Text = "Hover over a pixel";
            if (source == null)
            {
                summary.Text = "Image cleared • Open or paste another picture.";
                return;
            }
            summary.Text = $"{source.Name}   ·   {source.Width} × {source.Height} px" + (source.Flattened ? "   ·   Transparency on white" : "");
            x.Maximum = source.Width - 1;
            y.Maximum = source.Height - 1;
            dpi.Value = source.Dpi;
            Fit();
        }
        finally { loading = spinner.IsActive = false; }
    }

    private Point Center => new(viewport.ActualWidth / 2, viewport.ActualHeight / 2);
    private void Fit()
    {
        if (source == null || viewport.ActualWidth < 1 || viewport.ActualHeight < 1) return;
        fitting = true;
        scale = Math.Min(128 / Root.XamlRoot.RasterizationScale, Math.Min(viewport.ActualWidth / source.Width, viewport.ActualHeight / source.Height));
        ox = Center.X - scale * source.Width / 2;
        oy = Center.Y - scale * source.Height / 2;
        RefreshFrame();
    }

    private void Zoom(double value, Point around)
    {
        if (source == null) return;
        fitting = false;
        double nextScale = Math.Clamp(value * Root.XamlRoot.RasterizationScale, 0.002, 128) / Root.XamlRoot.RasterizationScale;
        ox = around.X - (around.X - ox) * nextScale / scale;
        oy = around.Y - (around.Y - oy) * nextScale / scale;
        scale = nextScale;
        RefreshFrame();
    }

    private async void RefreshFrame()
    {
        if (source != null)
        {
            ox = Math.Clamp(ox, Center.X - source.Width * scale, Center.X);
            oy = Math.Clamp(oy, Center.Y - source.Height * scale, Center.Y);
            double ppp = Root.XamlRoot.RasterizationScale;
            if (scale * ppp >= 1)
            {
                ox = Math.Round(ox * ppp) / ppp;
                oy = Math.Round(oy * ppp) / ppp;
            }
            hovered = null;
        }
        frameRevision++;
        if (source == null || rendering) return;
        rendering = true;
        try
        {
            await GuardAsync(async () =>
            {
                while (source != null)
                {
                    int revision = frameRevision;
                    double w = viewport.ActualWidth, h = viewport.ActualHeight;
                    if (w < 1 || h < 1) return;
                    double density = Root.XamlRoot.RasterizationScale;
                    if (!await DrawTiles(revision, w, h, density)) continue;
                    zoom.Text = $"{scale * Root.XamlRoot.RasterizationScale:P0}";
                    Overlay();
                    break;
                }
            });
        }
        finally { rendering = false; }
    }

    private int[]? Pixel(Point p, bool clamp = false)
    {
        if (source == null) return null;
        int px = (int)Math.Floor((p.X - ox) / scale), py = (int)Math.Floor((p.Y - oy) / scale);
        if (!clamp && (px < 0 || py < 0 || px >= source.Width || py >= source.Height)) return null;
        return [Math.Clamp(px, 0, source.Width - 1), Math.Clamp(py, 0, source.Height - 1)];
    }

    private void Press(object sender, PointerRoutedEventArgs e)
    {
        if (loading || pointer != null || source == null) return;
        canvasFocus.Focus(FocusState.Pointer);
        var p = e.GetCurrentPoint(viewport);
        start = p.Position;
        startX = ox;
        startY = oy;
        panning = pan.IsChecked == true || p.Properties.IsRightButtonPressed || p.Properties.IsMiddleButtonPressed;
        first = Pixel(start);
        if (!panning && first == null) return;
        if (viewport.CapturePointer(e.Pointer)) pointer = e.Pointer.PointerId;
        e.Handled = true;
    }

    private void Move(object sender, PointerRoutedEventArgs e)
    {
        if (loading || source == null) return;
        Point p = e.GetCurrentPoint(viewport).Position;
        if (pointer == e.Pointer.PointerId && panning)
        {
            fitting = false;
            ox = startX + p.X - start.X;
            oy = startY + p.Y - start.Y;
            RefreshFrame();
            return;
        }
        hovered = Pixel(p);
        HoverOutline();
        if (Pixel(p, pointer != null) is not int[] pixel) return;
        if (pointer == e.Pointer.PointerId && first != null) Overlay(first, pixel);
        SamplePixel(pixel);
    }

    private async void Release(object sender, PointerRoutedEventArgs e)
    {
        if (pointer != e.Pointer.PointerId) return;
        var end = e.GetCurrentPoint(viewport).Position;
        var from = first;
        bool drag = Math.Abs(start.X - end.X) + Math.Abs(start.Y - end.Y) >= 3;
        bool moveOnly = panning;
        pointer = null;
        viewport.ReleasePointerCapture(e.Pointer);
        if (moveOnly || from == null || Pixel(end, true) is not int[] to) return;
        if (drag) { a = from; b = to; next.SelectedIndex = 0; }
        else PlacePin(to);
        Coordinates();
        await GuardAsync(Inspect);
    }

    private void Cancel()
    {
        pointer = null;
        first = null;
        Overlay();
    }

    private void PlacePin(int[] pin)
    {
        if (next.SelectedIndex == 0) { a = pin; next.SelectedIndex = 1; }
        else { b = pin; next.SelectedIndex = 0; }
        SamplePixel(pin);
    }

    private async Task SetPin()
    {
        if (source == null) throw new InvalidOperationException("Open an image first.");
        PlacePin([Read(x), Read(y)]);
        await Inspect();
    }

    private void Coordinates()
    {
        if (((next.SelectedIndex == 0 ? a : b) ?? LastPin) is not int[] pin) return;
        x.Value = pin[0];
        y.Value = pin[1];
    }

    private void Reset()
    {
        readRevision++;
        a = b = first = null;
        result = null;
        x.Value = y.Value = 0;
        next.SelectedIndex = 0;
        Overlay();
        Display();
        RefreshLoupe();
    }

    private void RefreshLoupe()
    {
        if (loading) return;
        if ((hovered ?? LastPin) is int[] pin) SamplePixel(pin);
        else
        {
            sampleRevision++;
            pendingSample = null;
            hover.Text = "Hover over a pixel";
            loupe.Children.Clear();
        }
    }

    private static SolidColorBrush Brush(int[] c) => new(Windows.UI.Color.FromArgb(255, (byte)c[0], (byte)c[1], (byte)c[2]));
    private static void Draw(Canvas canvas, FrameworkElement child, double left, double top)
    {
        Canvas.SetLeft(child, left);
        Canvas.SetTop(child, top);
        canvas.Children.Add(child);
    }

    private async void SamplePixel(int[] p)
    {
        pendingSample = p;
        sampleRevision++;
        if (sampling) return;
        sampling = true;
        try
        {
            await GuardAsync(async () =>
            {
                while (pendingSample is int[] pin)
                {
                    pendingSample = null;
                    int revision = sampleRevision;
                    var sample = (await CallAsync(new { op = "loupe", pin })).Deserialize<Loupe>(options);
                    if (sample == null || revision != sampleRevision) continue;
                    loupe.Children.Clear();
                    for (int i = 0; i < sample.Cells.Length; i++)
                        if (sample.Cells[i] is int[] c)
                            Draw(loupe, new Rectangle { Width = 12, Height = 12, Fill = Brush(c) }, i % 7 * 12, i / 7 * 12);
                    Draw(loupe, new Rectangle { Width = 14, Height = 14, Stroke = new SolidColorBrush(Colors.Black), StrokeThickness = 3 }, 35, 35);
                    Draw(loupe, new Rectangle { Width = 12, Height = 12, Stroke = new SolidColorBrush(Colors.White), StrokeThickness = 1 }, 36, 36);
                    hover.Text = $"{sample.Hex}\nX {pin[0]}   Y {pin[1]} px\n{pin[0] * 96 / dpi.Value:0.##}, {pin[1] * 96 / dpi.Value:0.##} DIP";
                }
            });
        }
        finally { sampling = false; }
    }

    private void Overlay(int[]? from = null, int[]? to = null)
    {
        guides.Children.Clear();
        if (source == null) return;
        HoverOutline();
        void Line(double x1, double y1, double x2, double y2, Brush color, double width = 2)
        {
            guides.Children.Add(new Line { X1 = ox + x1 * scale, Y1 = oy + y1 * scale, X2 = ox + x2 * scale, Y2 = oy + y2 * scale, Stroke = color, StrokeThickness = width });
        }
        if (grid.IsChecked == true && scale >= 9)
        {
            var stroke = new SolidColorBrush(Windows.UI.Color.FromArgb(88, 90, 105, 125));
            for (int i = Math.Max(0, (int)(-ox / scale)); i <= Math.Min(source.Width, (viewport.ActualWidth - ox) / scale); i++)
                Line(i, 0, i, source.Height, stroke, 1);
            for (int i = Math.Max(0, (int)(-oy / scale)); i <= Math.Min(source.Height, (viewport.ActualHeight - oy) / scale); i++)
                Line(0, i, source.Width, i, stroke, 1);
        }
        var startPin = from ?? a;
        var endPin = to ?? b;
        if (startPin == null)
        {
            if (endPin != null) Pin(endPin, "B", secondary);
            return;
        }
        if (from == null && tool == 1 && result is Results r)
        {
            Line(r.Span[0], startPin[1] + 0.5, r.Span[2], startPin[1] + 0.5, primary, 4);
            Line(startPin[0] + 0.5, r.Span[1], startPin[0] + 0.5, r.Span[3], primary, 4);
        }
        if (from == null && tool == 2 && result?.Edge is Trace { Reference: int reference } trace)
        {
            void Run(int position, int lo, int hi, Brush color, double width)
            {
                if (trace.Vertical) Line(position, lo, position, hi, color, width);
                else Line(lo, position, hi, position, color, width);
            }
            Run(reference, trace.Start, trace.End, primary, 5);
            var aligned = new SolidColorBrush(Colors.LimeGreen);
            var offset = new SolidColorBrush(Colors.Orange);
            double cross = trace.Vertical ? oy : ox, size = trace.Vertical ? viewport.ActualHeight : viewport.ActualWidth;
            foreach (var run in trace.Runs)
                if (cross + run[1] * scale >= 0 && cross + run[0] * scale <= size)
                    Run(run[2], run[0], run[1], run[2] == reference ? aligned : offset, 3);
        }
        else if (endPin != null)
        {
            Line(startPin[0] + 0.5, startPin[1] + 0.5, endPin[0] + 0.5, endPin[1] + 0.5, secondary);
            if (from != null)
            {
                double dx = endPin[0] - startPin[0], dy = endPin[1] - startPin[1];
                Draw(guides, new Border
                {
                    CornerRadius = new(4), Padding = new(5), Background = new SolidColorBrush(Colors.Black),
                    Child = new TextBlock { Text = $"{Math.Sqrt(dx * dx + dy * dy):0.##} px", Foreground = new SolidColorBrush(Colors.White) }
                }, ox + (startPin[0] + endPin[0] + 1) * scale / 2, oy + (startPin[1] + endPin[1] + 1) * scale / 2);
            }
        }
        void Pin(int[] pin, string name, Brush brush)
        {
            double px = ox + (pin[0] + 0.5) * scale, py = oy + (pin[1] + 0.5) * scale;
            Draw(guides, new Ellipse { Width = 16, Height = 16, Stroke = new SolidColorBrush(Colors.White), StrokeThickness = 4 }, px - 8, py - 8);
            Draw(guides, new Ellipse { Width = 14, Height = 14, Stroke = brush, StrokeThickness = 3 }, px - 7, py - 7);
            Draw(guides, new Border { Background = brush, CornerRadius = new(6), Padding = new(6, 2, 6, 2), Child = new TextBlock { Text = name, Foreground = new SolidColorBrush(Colors.Black) } }, px + 8, py - 23);
        }
        Pin(startPin, "A", primary);
        if (endPin != null) Pin(endPin, "B", secondary);
    }

    private async Task Inspect()
    {
        if (LastPin == null || source == null) return;
        readRevision++;
        result = null;
        Display();
        Overlay();
        if (inspecting) return;
        inspecting = true;
        try
        {
            while (LastPin != null && source != null && !loading)
            {
                int revision = readRevision;
                var reply = await CallAsync(new
                {
                    op = "inspect", a = a ?? b, b = a == null ? null : b, dpi = Read(dpi), tolerance = Read(tolerance),
                    axis = (string)direction.SelectedItem, radius = Read(radius), threshold = Read(jump)
                });
                if (revision != readRevision) continue;
                result = reply.Deserialize<Results>(options);
                Display();
                Overlay();
                break;
            }
        }
        finally { inspecting = false; }
    }

    private void Copy(string value)
    {
        var content = new DataPackage();
        content.SetText(value);
        Clipboard.SetContent(content);
        Notify("Copied to the clipboard.", InfoBarSeverity.Success);
    }

    private Button CopyButton(string label, string value) => ActionButton(label, () => { Copy(value); return Task.CompletedTask; });

    private void Display()
    {
        var entries = analysis.Children;
        entries.Clear();
        rulerOptions.Visibility = ShowIf(tool == 1);
        edgeOptions.Visibility = ShowIf(tool == 2);
        if (result is not Results data)
        {
            entries.Add(Note(tool switch
            {
                0 => "Pick solid text at A and background at B. Avoid antialiased edges.",
                1 => "Place A inside a gutter for solid spans. Drag to measure the distance between two pixels.",
                _ => "Start A on the first pixel after a boundary and drag along the edge to B."
            }));
            return;
        }
        var report = new List<string>();
        void SampleRow(string label, Sample pin)
        {
            report.Add($"{label}: {pin.Hex} • {pin.Rgb} • {pin.Coordinates}");
            if (tool == 0)
                entries.Add(Strip(Label(label), new Border { Width = 28, Height = 28, CornerRadius = new(5), Background = Brush(pin.Color) },
                    CopyButton(pin.Hex, pin.Hex), CopyButton("RGB", pin.Rgb)));
            entries.Add(Note($"{label}   {pin.Coordinates}"));
        }
        SampleRow(a == null ? "B" : "A", data.A);
        if (data.B != null) SampleRow("B", data.B);
        if (tool == 0 && data.B != null && data.Checks != null)
        {
            entries.Add(new Border
            {
                Background = Brush(data.B.Color), Padding = new(10), CornerRadius = new(8),
                Child = new TextBlock { Text = "Aa   Sample", FontSize = 24, Foreground = Brush(data.A.Color), TextAlignment = TextAlignment.Center }
            });
            string summary = $"{data.Ratio:F3}:1   ·   WCAG 2.2";
            entries.Add(Heading(summary));
            report.Add(summary);
            foreach (var check in data.Checks)
            {
                string label = $"{check.Label}   {check.Threshold}:1";
                string verdict = check.Passed ? "Pass" : "Fail";
                entries.Add(Row(new Border(), Caption(label), Label(verdict)));
                report.Add($"{label} • {verdict}");
            }
            entries.Add(Note("Thresholds use the unrounded ratio. Large text: 18 pt regular or 14 pt bold."));
        }
        if (tool == 1 && a != null)
        {
            entries.Add(Label("Solid span at A"));
            report.Add(data.Solid);
            entries.Add(Note(data.Solid));
            if (data.Measure != null)
            {
                entries.Add(Label("Distance & gaps"));
                foreach (var metric in data.Measure)
                {
                    string text = $"{metric.Label}   {metric.Pixels:0.##} px   ·   {metric.Dips:0.##} DIP";
                    entries.Add(Note(text));
                    report.Add(text);
                }
                entries.Add(Note("Length joins pixel centers. Gaps exclude both endpoint pixels on each axis."));
            }
        }
        if (tool == 2 && data.Edge is Trace trace)
        {
            entries.Add(Note(trace.Summary));
            report.Add(trace.Summary);
            if (trace.Reference == null) return;
            if (trace.Hits < 2) entries.Add(Note("Only one line detected. Try a longer edge."));
            else if (trace.Shifted == 0) entries.Add(Note("All detected boundaries line up."));
            entries.Add(Note("Blue: reference • Green: aligned • Amber: shifted. Select a shift to magnify it."));
            int shown = 0;
            foreach (var run in trace.Runs)
            {
                int offset = run[2] - trace.Reference.GetValueOrDefault();
                string label = $"{trace.Along} {run[0]}–{run[1] - 1}   {trace.Across} {run[2]}   ({offset:+0;-0;0} px)";
                report.Add(label);
                if (offset == 0 || shown++ >= 40) continue;
                entries.Add(Click(label, () =>
                {
                    scale = 24 / Root.XamlRoot.RasterizationScale;
                    fitting = false;
                    ox = Center.X - (trace.Vertical ? run[2] : run[0]) * scale;
                    oy = Center.Y - (trace.Vertical ? run[0] : run[2]) * scale;
                    RefreshFrame();
                }));
            }
            if (shown > 40) entries.Add(Note("First 40 shifts shown; the report includes every run."));
        }
        if (data.B == null) entries.Add(Note(a == null ? "Choose a pixel for A." : "Choose a second pixel for B."));
        if (tool == 1 && a != null || data.B != null)
            entries.Add(CopyButton(tool switch { 0 => "Copy contrast report", 1 => "Copy measurements", _ => "Copy edge report" },
                string.Join(Environment.NewLine, report)));
    }
}
