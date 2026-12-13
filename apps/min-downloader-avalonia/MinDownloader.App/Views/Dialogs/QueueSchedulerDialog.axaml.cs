using Avalonia;
using Avalonia.Controls;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.VisualTree;
using MinDownloader.App.Models;
using MinDownloader.App.Services;
using MinDownloader.App.Utils;

namespace MinDownloader.App.Views.Dialogs;

public partial class QueueSchedulerDialog : Window
{
    private readonly MinCoreBridge _bridge;
    private List<DownloadQueue> _queues = [];
    private List<DownloadTaskSnapshot> _allTasks = [];
    private List<DownloadTaskSnapshot> _queueTasks = [];
    private List<DownloadTaskSnapshot> _availableTasks = [];
    private DownloadQueue? _editing;

    public QueueSchedulerDialog()
    {
        _bridge = null!;
        InitializeComponent();
    }

    public QueueSchedulerDialog(MinCoreBridge bridge)
    {
        _bridge = bridge;
        InitializeComponent();
        Opened += async (_, _) =>
        {
            WindowsShellInterop.ApplyWindowDwmStyle(this, ThemeService.Instance.IsDarkEffective);
            await ReloadQueuesAsync();
        };
    }

    private CheckBox[] DayCheckBoxes => [Day0Check, Day1Check, Day2Check, Day3Check, Day4Check, Day5Check, Day6Check];

    private async Task ReloadQueuesAsync(string? selectId = null)
    {
        try
        {
            _queues = await _bridge.ListQueuesAsync();
            _allTasks = await _bridge.ListDownloadsAsync();
            QueuesList.ItemsSource = null;
            QueuesList.ItemsSource = _queues;
            var target = selectId is not null ? _queues.FirstOrDefault(q => q.Id == selectId) : _queues.FirstOrDefault();
            if (target is not null)
            {
                QueuesList.SelectedItem = target;
                LoadQueueIntoForm(target);
            }
            else
            {
                _editing = null;
            }
        }
        catch { }
    }

    private void LoadQueueIntoForm(DownloadQueue q)
    {
        _editing = q;
        NameBox.Text = q.Name;
        MaxConcurrentInput.Value = q.MaxConcurrent;
        SpeedLimitBox.Text = q.SpeedLimitBps is > 0
            ? Formatters.FormatInvariantDouble(q.SpeedLimitBps.Value / (1024.0 * 1024.0))
            : "";
        EnableScheduleCheck.IsChecked = q.EnabledSchedule;
        StartTimeBox.Text = q.StartTime ?? "00:00";
        StopTimeBox.Text = q.StopTime ?? "06:00";

        var days = q.ActiveDays.Count > 0 ? q.ActiveDays : [0, 1, 2, 3, 4, 5, 6];
        var boxes = DayCheckBoxes;
        for (byte d = 0; d < 7; d++)
        {
            boxes[d].IsChecked = days.Contains(d);
        }

        for (int i = 0; i < PostActionCombo.ItemCount; i++)
        {
            if (PostActionCombo.Items[i] is ComboBoxItem { Tag: string tag } && tag == q.PostAction)
            {
                PostActionCombo.SelectedIndex = i;
                break;
            }
        }

        DeleteQueueBtn.IsEnabled = q.Id != "main-queue";
        RefreshQueueTasksView(q);
    }

    private void RefreshQueueTasksView(DownloadQueue q)
    {
        var taskById = _allTasks.ToDictionary(t => t.Id);
        var ordered = new List<DownloadTaskSnapshot>();
        foreach (var tid in q.TaskIds)
        {
            if (taskById.TryGetValue(tid, out var snap)) ordered.Add(snap);
        }
        foreach (var snap in _allTasks)
        {
            if (snap.QueueId == q.Id && ordered.All(x => x.Id != snap.Id))
                ordered.Add(snap);
        }

        _queueTasks = ordered;
        QueueTasksList.ItemsSource = null;
        QueueTasksList.ItemsSource = _queueTasks;

        _availableTasks = _allTasks
            .Where(t => t.QueueId != q.Id && t.Status != "completed")
            .ToList();
        AvailableTasksCombo.ItemsSource = _availableTasks.Select(t => $"{t.FileName} ({t.Status})").ToList();
        AvailableTasksCombo.SelectedIndex = _availableTasks.Count > 0 ? 0 : -1;
    }

    private void OnQueueSelectionChanged(object? sender, SelectionChangedEventArgs e)
    {
        if (QueuesList.SelectedItem is DownloadQueue q) LoadQueueIntoForm(q);
    }

    private void OnDaysPresetClick(object? sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string preset }) return;
        byte[] days = preset switch
        {
            "weekdays" => [1, 2, 3, 4, 5],
            "weekend" => [0, 6],
            _ => [0, 1, 2, 3, 4, 5, 6]
        };
        var boxes = DayCheckBoxes;
        for (byte d = 0; d < 7; d++) boxes[d].IsChecked = days.Contains(d);
    }

    private List<byte> CollectActiveDays()
    {
        var list = new List<byte>();
        var boxes = DayCheckBoxes;
        for (byte d = 0; d < 7; d++)
        {
            if (boxes[d].IsChecked == true) list.Add(d);
        }
        return list;
    }

    private void OnNewQueueClick(object? sender, RoutedEventArgs e)
    {
        var fresh = new DownloadQueue
        {
            Id = Guid.NewGuid().ToString(),
            Name = $"Hàng đợi mới {_queues.Count + 1}",
            MaxConcurrent = 4,
            ActiveDays = [0, 1, 2, 3, 4, 5, 6],
            StartTime = "00:00",
            StopTime = "06:00",
            PostAction = "none"
        };
        LoadQueueIntoForm(fresh);
        ShowStatus("Đang tạo hàng đợi mới — nhấn Lưu cấu hình để áp dụng.");
    }

    private async void OnSaveQueueClick(object? sender, RoutedEventArgs e)
    {
        if (_editing is null) OnNewQueueClick(sender, e);
        if (_editing is null) return;

        ulong? limitBps = null;
        if (Formatters.TryParseInvariantDouble(SpeedLimitBox.Text, out double mbps) && mbps > 0)
            limitBps = (ulong)(mbps * 1024 * 1024);

        string postAction = PostActionCombo.SelectedItem is ComboBoxItem { Tag: string t } ? t : "none";
        var activeDays = CollectActiveDays();

        var toSave = _editing with
        {
            Name = NameBox.Text?.Trim() ?? "Hàng đợi",
            MaxConcurrent = (ushort)Math.Clamp((int)(MaxConcurrentInput.Value ?? 4), 1, 16),
            SpeedLimitBps = limitBps,
            EnabledSchedule = EnableScheduleCheck.IsChecked == true,
            StartTime = string.IsNullOrWhiteSpace(StartTimeBox.Text) ? null : StartTimeBox.Text.Trim(),
            StopTime = string.IsNullOrWhiteSpace(StopTimeBox.Text) ? null : StopTimeBox.Text.Trim(),
            ActiveDays = activeDays,
            PostAction = postAction
        };

        try
        {
            var saved = await _bridge.SaveQueueAsync(toSave);
            await ReloadQueuesAsync(saved.Id);
            ShowStatus("Đã lưu cấu hình hàng đợi!");
        }
        catch (Exception ex) { ShowStatus(ex.Message); }
    }

    private async void OnAddTaskToQueueClick(object? sender, RoutedEventArgs e)
    {
        if (_editing is null || AvailableTasksCombo.SelectedIndex < 0 || AvailableTasksCombo.SelectedIndex >= _availableTasks.Count) return;
        try
        {
            var task = _availableTasks[AvailableTasksCombo.SelectedIndex];
            await _bridge.AssignTaskToQueueAsync(task.Id, _editing.Id);
            await ReloadQueuesAsync(_editing.Id);
            ShowStatus($"Đã thêm '{task.FileName}' vào hàng đợi.");
        }
        catch (Exception ex) { ShowStatus(ex.Message); }
    }

    private async void OnRemoveTaskFromQueueClick(object? sender, RoutedEventArgs e)
    {
        if (_editing is null || QueueTasksList.SelectedItem is not DownloadTaskSnapshot task) return;
        try
        {
            await _bridge.AssignTaskToQueueAsync(task.Id, null);
            await ReloadQueuesAsync(_editing.Id);
            ShowStatus($"Đã gỡ '{task.FileName}' khỏi hàng đợi.");
        }
        catch (Exception ex) { ShowStatus(ex.Message); }
    }

    private async void OnMoveTaskUpClick(object? sender, RoutedEventArgs e) => await MoveSelectedTaskAsync(-1);
    private async void OnMoveTaskDownClick(object? sender, RoutedEventArgs e) => await MoveSelectedTaskAsync(1);

    private async Task MoveSelectedTaskAsync(int delta)
    {
        if (_editing is null) return;
        int idx = QueueTasksList.SelectedIndex;
        int target = idx + delta;
        if (idx < 0 || target < 0 || target >= _queueTasks.Count) return;
        try
        {
            var ids = _queueTasks.Select(t => t.Id).ToList();
            (ids[idx], ids[target]) = (ids[target], ids[idx]);
            await _bridge.ReorderQueueTasksAsync(_editing.Id, ids);
            await ReloadQueuesAsync(_editing.Id);
            QueueTasksList.SelectedIndex = target;
        }
        catch (Exception ex) { ShowStatus(ex.Message); }
    }

    private async void OnStartQueueClick(object? sender, RoutedEventArgs e)
    {
        if (_editing is null) return;
        try
        {
            await _bridge.StartQueueAsync(_editing.Id);
            await ReloadQueuesAsync(_editing.Id);
            ShowStatus("Đã kích hoạt chạy hàng đợi!");
        }
        catch (Exception ex) { ShowStatus(ex.Message); }
    }

    private async void OnStopQueueClick(object? sender, RoutedEventArgs e)
    {
        if (_editing is null) return;
        try
        {
            await _bridge.StopQueueAsync(_editing.Id);
            await ReloadQueuesAsync(_editing.Id);
            ShowStatus("Đã dừng hàng đợi.");
        }
        catch (Exception ex) { ShowStatus(ex.Message); }
    }

    private async void OnDeleteQueueClick(object? sender, RoutedEventArgs e)
    {
        if (_editing is null || _editing.Id == "main-queue") return;
        try
        {
            await _bridge.DeleteQueueAsync(_editing.Id);
            await ReloadQueuesAsync();
            ShowStatus("Đã xóa hàng đợi.");
        }
        catch (Exception ex) { ShowStatus(ex.Message); }
    }

    private void ShowStatus(string msg) { StatusBanner.Text = msg; StatusBanner.IsVisible = true; }

    private void OnHeaderPointerPressed(object? sender, PointerPressedEventArgs e)
    {
        if (!e.GetCurrentPoint(this).Properties.IsLeftButtonPressed) return;
        if (e.Source is Visual v && v.FindAncestorOfType<Button>() is not null) return;
        BeginMoveDrag(e);
    }

    private void OnCloseClick(object? sender, RoutedEventArgs e) => Close(true);
}
