using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Threading;
using Avalonia.VisualTree;
using MinDownloader.App.Services;
using MinDownloader.App.ViewModels;

namespace MinDownloader.App.Views;

public partial class TransferPopupWindow : Window
{
    public TransferPopupViewModel? ViewModel => DataContext as TransferPopupViewModel;

    public TransferPopupWindow()
    {
        InitializeComponent();
        Opened += (_, _) => WindowsShellInterop.ApplyWindowDwmStyle(this, ThemeService.Instance.IsDarkEffective);
        Closed += (_, _) =>
        {
            WindowsShellInterop.SetTaskbarProgress(this, TaskbarProgressState.NoProgress);
            ViewModel?.Dispose();
        };
    }

    public void AttachViewModel(TransferPopupViewModel vm)
    {
        DataContext = vm;
        vm.TaskbarProgressUpdated += (state, done, total) =>
        {
            Dispatcher.UIThread.Post(() => WindowsShellInterop.SetTaskbarProgress(this, state, done, total));
        };
        vm.CloseRequested += () => Dispatcher.UIThread.Post(Close);
    }

    private void OnHeaderPointerPressed(object? sender, PointerPressedEventArgs e)
    {
        if (!e.GetCurrentPoint(this).Properties.IsLeftButtonPressed) return;
        if (e.Source is Visual v && v.FindAncestorOfType<Button>() is not null) return;
        BeginMoveDrag(e);
    }

    private void OnMinimizeBtnClick(object? sender, RoutedEventArgs e) => WindowState = WindowState.Minimized;

    private void OnCloseBtnClick(object? sender, RoutedEventArgs e) => Close();
}
