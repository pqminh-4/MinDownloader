using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.VisualTree;
using MinDownloader.App.ViewModels;

namespace MinDownloader.App.Views;

public partial class MiniDropzoneWindow : Window
{
    public MiniDropzoneViewModel? ViewModel => DataContext as MiniDropzoneViewModel;

    public MiniDropzoneWindow()
    {
        InitializeComponent();
        AddHandler(DragDrop.DragEnterEvent, (_, _) => { if (ViewModel is not null) ViewModel.IsDragHover = true; });
        AddHandler(DragDrop.DragLeaveEvent, (_, _) => { if (ViewModel is not null) ViewModel.IsDragHover = false; });
        AddHandler(DragDrop.DropEvent, OnDrop);
    }

    private void OnPillPointerPressed(object? sender, PointerPressedEventArgs e)
    {
        if (!e.GetCurrentPoint(this).Properties.IsLeftButtonPressed) return;
        if (e.Source is Visual v && v.FindAncestorOfType<Button>() is not null) return;
        BeginMoveDrag(e);
    }

    private void OnPillDoubleTapped(object? sender, TappedEventArgs e)
    {
        if (e.Source is Visual v && v.FindAncestorOfType<Button>() is not null) return;
        ViewModel?.OpenMain();
    }

    private async void OnPasteClick(object? sender, RoutedEventArgs e)
    {
        if (ViewModel is null || Clipboard is null) return;
#pragma warning disable CS0618
        var text = await Clipboard.GetTextAsync();
#pragma warning restore CS0618
        if (!string.IsNullOrWhiteSpace(text))
        {
            await ViewModel.CaptureUrlAsync(text);
        }
    }

    private async void OnDrop(object? sender, DragEventArgs e)
    {
        if (ViewModel is null) return;
        ViewModel.IsDragHover = false;
#pragma warning disable CS0618
        var text = e.Data.GetText();
#pragma warning restore CS0618
        if (!string.IsNullOrWhiteSpace(text))
        {
            await ViewModel.CaptureUrlAsync(text);
        }
    }
}
