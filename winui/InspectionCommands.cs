using System.Runtime.InteropServices.WindowsRuntime;
using Microsoft.UI;
using Microsoft.UI.Input;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Xaml.Shapes;
using Windows.ApplicationModel.DataTransfer;
using Windows.Storage;
using Windows.System;
using Windows.UI.Core;

namespace RustyPreview;

public sealed partial class MainWindow
{
    private readonly Canvas hoverMark = new() { IsHitTestVisible = false };

    private static Grid Tune(NumberBox input, string help)
    {
        var slider = new Slider
        {
            Minimum = input.Minimum, Maximum = input.Maximum, Value = input.Value,
            StepFrequency = 1, VerticalAlignment = VerticalAlignment.Bottom
        };
        AutomationProperties.SetName(slider, $"{input.Header}");
        ToolTipService.SetToolTip(slider, help);
        ToolTipService.SetToolTip(input, help);
        slider.ValueChanged += (_, e) => input.Value = e.NewValue;
        input.ValueChanged += (_, e) => { if (double.IsFinite(e.NewValue)) slider.Value = e.NewValue; };
        return RustyUi.Cells((input, 1), (slider, 1.4));
    }

    private void WireViewport()
    {
        AutomationProperties.SetName(canvasFocus, "Image inspection. F fits, 1 restores actual size, arrows nudge the last pin.");
        viewport.Children.Add(hoverMark);
        Canvas.SetZIndex(hoverMark, 2);
        pan.Click += (_, _) => HoverOutline();
        AddAccelerator(VirtualKey.O, VirtualKeyModifiers.Control, async () => await GuardAsync(OpenImage));
        Root.PreviewKeyDown += ImageKeys;
        Root.AllowDrop = true;
        Root.DragOver += (_, e) =>
        {
            if (e.DataView.Contains(StandardDataFormats.StorageItems)) e.AcceptedOperation = DataPackageOperation.Copy;
        };
        Root.Drop += async (_, e) =>
        {
            if (!e.DataView.Contains(StandardDataFormats.StorageItems)) return;
            var deferral = e.GetDeferral();
            try
            {
                await GuardAsync(async () =>
                {
                    var items = await e.DataView.GetStorageItemsAsync();
                    if (items.Count != 1 || items[0] is not StorageFile item)
                        throw new InvalidOperationException("Drop one PNG, JPEG, BMP or WebP image.");
                    await ReviewImage([item.Path]);
                });
            }
            finally { deferral.Complete(); }
        };
    }

    private async Task OpenImage()
    {
        if (loading) return;
        if (await OpenFileAsync(".png", ".jpg", ".jpeg", ".bmp", ".webp") is string path) await ReviewImage([path]);
    }

    private async Task ReviewImage(string[] paths)
    {
        if (paths.Length != 1 || !LocalInputPaths(paths) || System.IO.Path.GetExtension(paths[0]).ToLowerInvariant() is not
             (".png" or ".jpg" or ".jpeg" or ".bmp" or ".webp"))
            throw new InvalidOperationException("Open one PNG, JPEG, BMP or WebP image.");
        if (LastPin != null && !await ConfirmAsync("Replace this measurement?",
            "Opening the new image clears both pins and the current report.", "Open image")) return;
        await Load(new { op = "open", paths });
    }

    private static bool Held(VirtualKey key) =>
        (InputKeyboardSource.GetKeyStateForCurrentThread(key) & CoreVirtualKeyStates.Down) != 0;

    private async void ImageKeys(object sender, KeyRoutedEventArgs e)
    {
        if (loading || source == null || hostDialog || hostCheckingClose || hostClosing || Held(VirtualKey.Menu) ||
            FocusManager.GetFocusedElement(Root.XamlRoot) is TextBox or NumberBox or ComboBox) return;
        if (Held(VirtualKey.Control))
        {
            if (e.Key == VirtualKey.C && !Held(VirtualKey.Shift) && (hovered ?? LastPin) is int[] pin)
            {
                e.Handled = true;
                await GuardAsync(async () =>
                {
                    var sample = await CallAsync(new { op = "loupe", pin });
                    Copy(sample.GetProperty("hex").GetString() ?? "");
                });
            }
            return;
        }
        if (e.Key == VirtualKey.Escape)
        {
            viewport.ReleasePointerCaptures();
            pointer = null;
            panning = false;
            pan.IsChecked = false;
            Reset();
            e.Handled = true;
            return;
        }
        if (pointer != null) return;
        switch (e.Key)
        {
            case VirtualKey.F: Fit(); break;
            case VirtualKey.Number1: Zoom(1 / Root.XamlRoot.RasterizationScale, Center); break;
            case VirtualKey.Add or (VirtualKey)0xBB: Zoom(scale * 2, Center); break;
            case VirtualKey.Subtract or (VirtualKey)0xBD: Zoom(scale / 2, Center); break;
            case VirtualKey.Left or VirtualKey.Up or VirtualKey.Right or VirtualKey.Down:
                if (LastPin is not int[] last) return;
                int dx = e.Key == VirtualKey.Left ? -1 : e.Key == VirtualKey.Right ? 1 : 0;
                int dy = e.Key == VirtualKey.Up ? -1 : e.Key == VirtualKey.Down ? 1 : 0;
                int[] moved = [Math.Clamp(last[0] + dx, 0, source.Width - 1), Math.Clamp(last[1] + dy, 0, source.Height - 1)];
                if (ReferenceEquals(last, a)) a = moved; else b = moved;
                e.Handled = true;
                SamplePixel(moved);
                Coordinates();
                await GuardAsync(Inspect);
                return;
            default: return;
        }
        e.Handled = true;
    }

    private void HoverOutline()
    {
        hoverMark.Children.Clear();
        if (hovered is not int[] pin || pan.IsChecked == true || (pointer != null && panning)) return;
        double size = Math.Max(5, scale), left = ox + (pin[0] + 0.5) * scale, top = oy + (pin[1] + 0.5) * scale;
        foreach (var (color, thickness) in new[] { (Colors.Black, 3), (Colors.White, 1) })
        {
            double side = size + thickness;
            Draw(hoverMark, new Rectangle { Width = side, Height = side, Stroke = new SolidColorBrush(color), StrokeThickness = thickness },
                left - side / 2, top - side / 2);
        }
    }

    private async Task<bool> DrawTiles(int revision, double w, double h, double density)
    {
        // A single bounded frame would downsample a large monitor even in 1:1 mode.
        const int extent = 2048;
        int totalWidth = (int)Math.Ceiling(w * density), totalHeight = (int)Math.Ceiling(h * density);
        var frame = new Canvas { Width = w, Height = h };
        for (int y0 = 0; y0 < totalHeight; y0 += extent)
        {
            for (int x0 = 0; x0 < totalWidth; x0 += extent)
            {
                int width = Math.Min(extent, totalWidth - x0), height = Math.Min(extent, totalHeight - y0);
                var data = await CallAsync(new
                {
                    op = "frame", left = (x0 / density - ox) / scale, top = (y0 / density - oy) / scale,
                    scale = scale * density, width, height
                });
                if (revision != frameRevision) return false;
                var bitmap = new WriteableBitmap(width, height);
                using var stream = bitmap.PixelBuffer.AsStream();
                stream.Write(data.GetProperty("pixels").GetBytesFromBase64());
                bitmap.Invalidate();
                Draw(frame, new Image
                {
                    Width = width / density, Height = height / density, Source = bitmap, Stretch = Stretch.Fill
                }, x0 / density, y0 / density);
            }
        }
        tiles.Children.Clear();
        tiles.Children.Add(frame);
        return true;
    }
}
