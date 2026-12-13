using System.ComponentModel;
using System.Runtime.CompilerServices;

namespace MinDownloader.App.Services;

/// <summary>
/// Instant 0ms bilingual localization service (Vietnamese default + English).
/// Supports Avalonia XAML binding via `{Binding [Key], Source={x:Static services:LocalizationService.Instance}}`.
/// </summary>
public sealed class LocalizationService : INotifyPropertyChanged
{
    public static LocalizationService Instance { get; } = new();

    private string _language = "vi";

    public event PropertyChangedEventHandler? PropertyChanged;

    public string Language
    {
        get => _language;
        set
        {
            var normalized = string.Equals(value, "en", StringComparison.OrdinalIgnoreCase) ? "en" : "vi";
            if (_language == normalized) return;
            _language = normalized;
            OnPropertyChanged(nameof(Language));
            OnPropertyChanged(nameof(LanguageBadge));
            OnPropertyChanged("Item[]");
            OnPropertyChanged(string.Empty);
        }
    }

    public string LanguageBadge => _language == "vi" ? "VI" : "EN";

    public string this[string key] => Get(key);

    public string Get(string key)
    {
        var dict = _language == "en" ? En : Vi;
        if (dict.TryGetValue(key, out var val)) return val;
        if (Vi.TryGetValue(key, out var fallback)) return fallback;
        return key;
    }

    public void ToggleLanguage() => Language = _language == "vi" ? "en" : "vi";

    private void OnPropertyChanged([CallerMemberName] string? name = null)
        => PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(name));

    private static readonly Dictionary<string, string> Vi = new()
    {
        // App & Chrome
        ["App.Name"] = "Min Downloader",
        ["App.Subtitle"] = "Native Crystal Studio",
        ["App.EngineReady"] = "ĐỘNG CƠ SẴN SÀNG",
        ["App.Threads"] = "LUỒNG",
        ["App.DropTitle"] = "Thả liên kết URL để bắt đầu tải siêu tốc",
        ["App.DropSubtitle"] = "Tự động phân mảnh đa luồng HTTP Range & kiểm tra toàn vẹn",
        ["App.ClipboardDetected"] = "Phát hiện URL trong Clipboard:",
        ["App.DownloadNow"] = "Tải ngay",
        ["App.GrabMedia"] = "Bắt Video",
        ["App.Dismiss"] = "Bỏ qua",

        // Topbar
        ["Topbar.AddUrl"] = "Thêm URL",
        ["Topbar.MediaGrabber"] = "Bắt Video",
        ["Topbar.BatchUrl"] = "Batch URL",
        ["Topbar.Scheduler"] = "Hàng đợi",
        ["Topbar.SpeedLimit"] = "Giới hạn",
        ["Topbar.Unlimited"] = "MAX",
        ["Topbar.SearchPlaceholder"] = "Tìm tệp tin, tên miền, mã hash...",
        ["Topbar.MiniWidget"] = "Mini Dropzone",
        ["Topbar.Settings"] = "Cài đặt",
        ["Topbar.ResumeAll"] = "Tiếp tục tất cả",
        ["Topbar.PauseAll"] = "Tạm dừng tất cả",
        ["Topbar.Resume"] = "Tiếp tục",
        ["Topbar.Pause"] = "Tạm dừng",
        ["Topbar.Delete"] = "Xóa",
        ["Topbar.ThemeToggleTip"] = "Chuyển Sáng / Tối (Chuột phải: Theo Windows)",

        // Sidebar
        ["Sidebar.SmartCategories"] = "DANH MỤC THÔNG MINH",
        ["Sidebar.CatActive"] = "Đang tải",
        ["Sidebar.CatAll"] = "Tất cả tệp",
        ["Sidebar.CatCompleted"] = "Hoàn tất",
        ["Sidebar.CatPrograms"] = "Phần mềm",
        ["Sidebar.CatCompressed"] = "Tệp nén",
        ["Sidebar.CatVideo"] = "Video & HLS",
        ["Sidebar.CatMusic"] = "Âm nhạc",
        ["Sidebar.CatDocuments"] = "Tài liệu",
        ["Sidebar.CatOther"] = "Khác",
        ["Sidebar.QueuesHeader"] = "HÀNG ĐỢI ĐIỀU PHỐI",
        ["Sidebar.ManageQueues"] = "Quản lý",
        ["Sidebar.ExtBridge"] = "Cầu nối Extension",
        ["Sidebar.ExtConnected"] = "Đang kết nối",
        ["Sidebar.ExtOffline"] = "Ngoại tuyến",
        ["Sidebar.TasksCount"] = "tác vụ",

        // Right Telemetry Sidebar
        ["Telemetry.ThroughputTitle"] = "TỐC ĐỘ TẢI TRỰC TIẾP",
        ["Telemetry.PeakSession"] = "ĐỈNH PHIÊN",
        ["Telemetry.ActiveThreads"] = "LUỒNG MỞ",
        ["Telemetry.SparklineTitle"] = "Lưu lượng thời gian thực (60s)",
        ["Telemetry.SelectedTask"] = "CHI TIẾT PHÂN ĐOẠN",
        ["Telemetry.TabSegments"] = "Phân đoạn",
        ["Telemetry.TabLogs"] = "Nhật ký",
        ["Telemetry.TabChecksum"] = "Checksum",
        ["Telemetry.NoTaskSelected"] = "Chọn một tác vụ để xem bản đồ luồng & nhật ký HTTP Range.",
        ["Telemetry.LegendDone"] = "Xong",
        ["Telemetry.LegendActive"] = "Đang ghi",
        ["Telemetry.LegendSplit"] = "Chẻ luồng",
        ["Telemetry.LegendPending"] = "Chờ",
        ["Telemetry.DiskFree"] = "Ổ đĩa trống",
        ["Telemetry.ZeroMerge"] = "Ghi thẳng .minpart",
        ["Telemetry.InspectorToggle"] = "Bảng thông số",

        // List / Cards
        ["List.SectionTitle"] = "Danh sách tải xuống",
        ["List.EmptyTitle"] = "Chưa có tác vụ tải xuống phù hợp",
        ["List.EmptySubtitle"] = "Nhấn 'Thêm URL', kéo thả liên kết vào cửa sổ, hoặc bắt link tự động từ Chrome/Edge.",
        ["List.SelectedCount"] = "đã chọn",
        ["List.SelectAll"] = "Chọn tất cả",
        ["List.ClearSelection"] = "Bỏ chọn",
        ["Status.Probing"] = "Đang dò URL",
        ["Status.Queued"] = "Hàng đợi",
        ["Status.Downloading"] = "Đang tải",
        ["Status.Merging"] = "Đang ghép FFmpeg",
        ["Status.Verifying"] = "Kiểm tra Hash",
        ["Status.Paused"] = "Đã dừng",
        ["Status.Completed"] = "Hoàn tất",
        ["Status.Failed"] = "Lỗi tải",
        ["Status.HashMatch"] = "Hash khớp",
        ["Status.HashMismatch"] = "Sai Hash",

        // Actions
        ["Action.Pause"] = "Tạm dừng",
        ["Action.Resume"] = "Tiếp tục",
        ["Action.OpenFile"] = "Mở tệp",
        ["Action.OpenFolder"] = "Mở thư mục",
        ["Action.TransferPopup"] = "Cửa sổ tiến độ chi tiết",
        ["Action.RefreshUrl"] = "Làm mới liên kết hết hạn",
        ["Action.Delete"] = "Xóa tác vụ",
        ["Action.Inspect"] = "Xem phân đoạn",

        // Checksum
        ["Checksum.Algorithm"] = "Thuật toán",
        ["Checksum.ExpectedPlaceholder"] = "Dán mã hash đối chiếu (tùy chọn)...",
        ["Checksum.VerifyBtn"] = "Kiểm tra ngay",
        ["Checksum.Verifying"] = "Đang băm...",
        ["Checksum.CopyHash"] = "Chép Hash",
        ["Checksum.Copied"] = "Đã chép!",
        ["Checksum.Match"] = "KHỚP TUYỆT ĐỐI",
        ["Checksum.Mismatch"] = "SAI LỆCH",
        ["Checksum.Computed"] = "ĐÃ TÍNH",

        // Modals
        ["AddModal.TitleNew"] = "Thêm Tác vụ Tải mới",
        ["AddModal.TitleRefresh"] = "Làm mới Liên kết Hết hạn",
        ["AddModal.TitleIntercept"] = "Bắt liên kết từ Trình duyệt",
        ["AddModal.UrlLabel"] = "Địa chỉ URL tải xuống",
        ["AddModal.Paste"] = "Dán",
        ["AddModal.Probe"] = "Phân tích",
        ["AddModal.Probing"] = "Đang dò...",
        ["AddModal.FileName"] = "Tên tệp lưu trữ",
        ["AddModal.SaveDir"] = "Thư mục lưu trữ",
        ["AddModal.Browse"] = "Chọn...",
        ["AddModal.Connections"] = "Số luồng song song",
        ["AddModal.SpeedLimit"] = "Giới hạn tốc độ (MB/s)",
        ["AddModal.Queue"] = "Hàng đợi",
        ["AddModal.NoQueue"] = "Không gán (Tải độc lập)",
        ["AddModal.Advanced"] = "Tùy chọn nâng cao (Referer, Cookies, Checksum)",
        ["AddModal.Cancel"] = "Hủy bỏ",
        ["AddModal.DownloadLater"] = "Tải sau",
        ["AddModal.DownloadNow"] = "Tải ngay",
        ["AddModal.SaveRefresh"] = "Cập nhật URL & Tiếp tục",

        // Media Grabber
        ["Media.Title"] = "Media & Stream Grabber Studio",
        ["Media.Subtitle"] = "Trích xuất Video 4K / YouTube / HLS (.m3u8) / Thuyết minh & Phụ đề Song ngữ",
        ["Media.Analyze"] = "Phân tích Media",
        ["Media.Analyzing"] = "Đang phân tích...",
        ["Media.InstallYtdlp"] = "Cài yt-dlp (1-Click)",
        ["Media.DownloadNow"] = "Tải & Ghép luồng ngay",
        ["Media.AudioOnly"] = "Chỉ trích xuất Âm thanh",
        ["Media.EmbedSubs"] = "Nhúng phụ đề (.SRT)",
        ["Media.EmbedChapters"] = "Nhúng dấu mốc Chương/Tập",

        // Batch
        ["Batch.Title"] = "Tải Hàng Loạt theo Mẫu Wildcard",
        ["Batch.Subtitle"] = "Mở rộng chuỗi số [01-20] hoặc ký tự [a-z] thành danh sách tải song song",
        ["Batch.Expand"] = "Xem trước",
        ["Batch.StartImmediately"] = "Bắt đầu tải ngay sau khi thêm",
        ["Batch.AddBtn"] = "Thêm vào trình tải",

        // Queue
        ["Queue.Title"] = "Quản lý Hàng đợi & Lập lịch Tự động",
        ["Queue.New"] = "Tạo hàng đợi",
        ["Queue.Save"] = "Lưu cấu hình",
        ["Queue.Delete"] = "Xóa",
        ["Queue.Start"] = "Chạy ngay",
        ["Queue.Stop"] = "Dừng lại",

        // Settings
        ["Settings.Title"] = "Cài đặt Min Downloader",
        ["Settings.TabEngine"] = "Động cơ & Mạng",
        ["Settings.TabCategories"] = "Danh mục tự động",
        ["Settings.TabExtension"] = "Extension Hub",
        ["Settings.TabSystem"] = "Giao diện & Hệ thống",
        ["Settings.Save"] = "Lưu cài đặt",
        ["Settings.Saved"] = "Đã lưu cài đặt!",

        // Transfer Popup
        ["Transfer.Title"] = "Tiến độ tải trực tiếp",
        ["Transfer.TabStatus"] = "Trạng thái tải",
        ["Transfer.TabSpeed"] = "Giới hạn tốc độ",
        ["Transfer.TabPost"] = "Sau khi hoàn tất",
        ["Transfer.PinOnTop"] = "Ghim nổi",
        ["Transfer.OpenMain"] = "Mở Studio chính",
        ["Transfer.Close"] = "Đóng cửa sổ",
        ["Transfer.AutoOpenFile"] = "Tự động mở tệp tin ngay khi tải xong",
        ["Transfer.AutoOpenFolder"] = "Tự động mở thư mục chứa tệp khi hoàn tất",
        ["Transfer.AutoClose"] = "Tự động đóng cửa sổ này khi tải hoàn tất",

        // Power Banner & Updater
        ["Power.Title"] = "CẢNH BÁO AN TOÀN NGUỒN ĐIỆN",
        ["Power.Cancel"] = "Hủy lệnh nguồn ngay",
        ["Updater.BannerTitle"] = "Đã có phiên bản mới",
        ["Updater.ViewBtn"] = "Xem & Cập nhật",
        ["Updater.UpdateNow"] = "Cập nhật ngay",
        ["Updater.Skip"] = "Bỏ qua bản này",
        ["Updater.Later"] = "Để sau",
        ["Updater.UpToDate"] = "Bạn đang dùng phiên bản mới nhất!",

        // Delete Modal
        ["Delete.Title"] = "Xác nhận xóa tác vụ",
        ["Delete.DeleteDisk"] = "Xóa vĩnh viễn tệp tin đã tải trên ổ cứng",
        ["Delete.Confirm"] = "Xóa ngay",
        ["Delete.Cancel"] = "Giữ lại",

        // Tray
        ["Tray.Open"] = "Mở Min Downloader",
        ["Tray.ResumeAll"] = "Tiếp tục tất cả",
        ["Tray.PauseAll"] = "Tạm dừng tất cả",
        ["Tray.MiniDropzone"] = "Hiện / Ẩn Mini Dropzone",
        ["Tray.CheckUpdate"] = "Kiểm tra cập nhật...",
        ["Tray.Quit"] = "Thoát hoàn toàn",

        // Mini Dropzone
        ["Mini.DropHere"] = "Thả URL vào đây",
        ["Mini.IdleReady"] = "Sẵn sàng nhận liên kết",
        ["Mini.ActiveUnit"] = "đang tải",

        // V2 Extensions: Filters, Sorting, Context Menu, Properties, Import/Export, Media, Settings
        ["Filter.All"] = "Tất cả",
        ["Filter.Active"] = "Đang tải",
        ["Filter.Paused"] = "Đã dừng",
        ["Filter.Failed"] = "Lỗi",
        ["Filter.Queued"] = "Chờ",
        ["Filter.Completed"] = "Xong",
        ["Sort.Date"] = "Mới nhất",
        ["Sort.Name"] = "Tên tệp",
        ["Sort.Size"] = "Dung lượng",
        ["Sort.Progress"] = "Tiến độ",
        ["Sort.Speed"] = "Tốc độ",
        ["Sort.Status"] = "Trạng thái",
        ["Action.ClearCompleted"] = "Dọn tác vụ xong",
        ["Action.RetryFailed"] = "Thử lại lỗi",
        ["Action.Import"] = "Nhập danh sách",
        ["Action.Export"] = "Xuất danh sách",
        ["Action.EditProperties"] = "Thuộc tính / Chỉnh sửa",
        ["Action.CopyUrl"] = "Chép địa chỉ URL",
        ["Action.AssignQueue"] = "Gán hàng đợi",
        ["Action.ScanDefender"] = "Quét Windows Defender",
        ["Action.ExtractZip"] = "Giải nén ZIP",
        ["Media.InstallFfmpeg"] = "Cài FFmpeg (1-Click)",
        ["Media.UpdateYtdlp"] = "Cập nhật yt-dlp",
        ["Media.PlaylistSelectAll"] = "Chọn tất cả",
        ["Media.PlaylistSelectNone"] = "Bỏ chọn",
        ["Media.DownloadSelected"] = "Tải mục đã chọn",
        ["Settings.TabMedia"] = "Media & Công cụ",
        ["Settings.TabSecurity"] = "Bảo mật & Dữ liệu",
        ["Transfer.TabLogs"] = "Nhật ký",
        ["Transfer.Minimize"] = "Thu nhỏ",
        ["Palette.SearchPlaceholder"] = "Tìm lệnh hoặc tác vụ tải xuống...",
    };

    private static readonly Dictionary<string, string> En = new()
    {
        ["App.Name"] = "Min Downloader",
        ["App.Subtitle"] = "Native Crystal Studio",
        ["App.EngineReady"] = "ENGINE READY",
        ["App.Threads"] = "THREADS",
        ["App.DropTitle"] = "Drop URL Link to Start Accelerated Download",
        ["App.DropSubtitle"] = "Automatic HTTP Range multi-segment splitting & integrity check",
        ["App.ClipboardDetected"] = "Downloadable URL detected in Clipboard:",
        ["App.DownloadNow"] = "Download Now",
        ["App.GrabMedia"] = "Grab Video",
        ["App.Dismiss"] = "Dismiss",

        ["Topbar.AddUrl"] = "Add URL",
        ["Topbar.MediaGrabber"] = "Grab Video",
        ["Topbar.BatchUrl"] = "Batch URL",
        ["Topbar.Scheduler"] = "Queues",
        ["Topbar.SpeedLimit"] = "Limit",
        ["Topbar.Unlimited"] = "MAX",
        ["Topbar.SearchPlaceholder"] = "Search filename, domain, hash...",
        ["Topbar.MiniWidget"] = "Mini Dropzone",
        ["Topbar.Settings"] = "Settings",
        ["Topbar.ResumeAll"] = "Resume All",
        ["Topbar.PauseAll"] = "Pause All",
        ["Topbar.Resume"] = "Resume",
        ["Topbar.Pause"] = "Pause",
        ["Topbar.Delete"] = "Delete",
        ["Topbar.ThemeToggleTip"] = "Toggle Light / Dark (Right-click: Follow Windows)",

        ["Sidebar.SmartCategories"] = "SMART CATEGORIES",
        ["Sidebar.CatActive"] = "Active",
        ["Sidebar.CatAll"] = "All Downloads",
        ["Sidebar.CatCompleted"] = "Completed",
        ["Sidebar.CatPrograms"] = "Programs",
        ["Sidebar.CatCompressed"] = "Archives",
        ["Sidebar.CatVideo"] = "Video & HLS",
        ["Sidebar.CatMusic"] = "Music",
        ["Sidebar.CatDocuments"] = "Documents",
        ["Sidebar.CatOther"] = "Other",
        ["Sidebar.QueuesHeader"] = "QUEUE ORCHESTRATOR",
        ["Sidebar.ManageQueues"] = "Manage",
        ["Sidebar.ExtBridge"] = "Extension Bridge",
        ["Sidebar.ExtConnected"] = "Connected",
        ["Sidebar.ExtOffline"] = "Offline",
        ["Sidebar.TasksCount"] = "tasks",

        ["Telemetry.ThroughputTitle"] = "LIVE NETWORK THROUGHPUT",
        ["Telemetry.PeakSession"] = "SESSION PEAK",
        ["Telemetry.ActiveThreads"] = "ACTIVE THREADS",
        ["Telemetry.SparklineTitle"] = "Real-time speed history (60s)",
        ["Telemetry.SelectedTask"] = "SEGMENT INSPECTOR",
        ["Telemetry.TabSegments"] = "Segments",
        ["Telemetry.TabLogs"] = "Logs",
        ["Telemetry.TabChecksum"] = "Checksum",
        ["Telemetry.NoTaskSelected"] = "Select a download task to inspect dynamic segments & HTTP Range logs.",
        ["Telemetry.LegendDone"] = "Done",
        ["Telemetry.LegendActive"] = "Writing",
        ["Telemetry.LegendSplit"] = "Split",
        ["Telemetry.LegendPending"] = "Pending",
        ["Telemetry.DiskFree"] = "Disk Free",
        ["Telemetry.ZeroMerge"] = "Zero-Merge .minpart",
        ["Telemetry.InspectorToggle"] = "Telemetry",

        ["List.SectionTitle"] = "Downloads",
        ["List.EmptyTitle"] = "No matching download tasks",
        ["List.EmptySubtitle"] = "Click 'Add URL', drag & drop a link onto the window, or intercept from Chrome/Edge.",
        ["List.SelectedCount"] = "selected",
        ["List.SelectAll"] = "Select All",
        ["List.ClearSelection"] = "Clear",
        ["Status.Probing"] = "Probing",
        ["Status.Queued"] = "Queued",
        ["Status.Downloading"] = "Downloading",
        ["Status.Merging"] = "Muxing FFmpeg",
        ["Status.Verifying"] = "Verifying Hash",
        ["Status.Paused"] = "Paused",
        ["Status.Completed"] = "Completed",
        ["Status.Failed"] = "Failed",
        ["Status.HashMatch"] = "Hash Match",
        ["Status.HashMismatch"] = "Hash Mismatch",

        ["Action.Pause"] = "Pause",
        ["Action.Resume"] = "Resume",
        ["Action.OpenFile"] = "Open File",
        ["Action.OpenFolder"] = "Open Folder",
        ["Action.TransferPopup"] = "Detailed Progress Window",
        ["Action.RefreshUrl"] = "Refresh Expired URL",
        ["Action.Delete"] = "Delete Task",
        ["Action.Inspect"] = "Inspect Segments",

        ["Checksum.Algorithm"] = "Algorithm",
        ["Checksum.ExpectedPlaceholder"] = "Paste expected hash to compare (optional)...",
        ["Checksum.VerifyBtn"] = "Verify Now",
        ["Checksum.Verifying"] = "Hashing...",
        ["Checksum.CopyHash"] = "Copy Hash",
        ["Checksum.Copied"] = "Copied!",
        ["Checksum.Match"] = "EXACT MATCH",
        ["Checksum.Mismatch"] = "MISMATCH",
        ["Checksum.Computed"] = "COMPUTED",

        ["AddModal.TitleNew"] = "Add New Download",
        ["AddModal.TitleRefresh"] = "Refresh Expired Download Link",
        ["AddModal.TitleIntercept"] = "Intercepted Browser Download",
        ["AddModal.UrlLabel"] = "Download URL",
        ["AddModal.Paste"] = "Paste",
        ["AddModal.Probe"] = "Probe",
        ["AddModal.Probing"] = "Probing...",
        ["AddModal.FileName"] = "Save As Filename",
        ["AddModal.SaveDir"] = "Save Folder",
        ["AddModal.Browse"] = "Browse...",
        ["AddModal.Connections"] = "Parallel Connections",
        ["AddModal.SpeedLimit"] = "Speed Limit (MB/s)",
        ["AddModal.Queue"] = "Queue",
        ["AddModal.NoQueue"] = "None (Standalone)",
        ["AddModal.Advanced"] = "Advanced Options (Referer, Cookies, Checksum)",
        ["AddModal.Cancel"] = "Cancel",
        ["AddModal.DownloadLater"] = "Download Later",
        ["AddModal.DownloadNow"] = "Download Now",
        ["AddModal.SaveRefresh"] = "Update URL & Resume",

        ["Media.Title"] = "Media & Stream Grabber Studio",
        ["Media.Subtitle"] = "4K Video / YouTube / HLS (.m3u8) / Voiceover & Bilingual Subtitles",
        ["Media.Analyze"] = "Analyze Stream",
        ["Media.Analyzing"] = "Analyzing...",
        ["Media.InstallYtdlp"] = "Install yt-dlp (1-Click)",
        ["Media.DownloadNow"] = "Download & Mux Now",
        ["Media.AudioOnly"] = "Extract Audio Only",
        ["Media.EmbedSubs"] = "Embed Subtitles (.SRT)",
        ["Media.EmbedChapters"] = "Embed Episode Chapters",

        ["Batch.Title"] = "Batch Wildcard URL Generator",
        ["Batch.Subtitle"] = "Expand numeric [01-20] or alpha [a-z] patterns into queued downloads",
        ["Batch.Expand"] = "Preview",
        ["Batch.StartImmediately"] = "Start downloading immediately",
        ["Batch.AddBtn"] = "Add Batch Downloads",

        ["Queue.Title"] = "Queue Orchestrator & Scheduler",
        ["Queue.New"] = "New Queue",
        ["Queue.Save"] = "Save Changes",
        ["Queue.Delete"] = "Delete",
        ["Queue.Start"] = "Start Now",
        ["Queue.Stop"] = "Stop",

        ["Settings.Title"] = "Min Downloader Settings",
        ["Settings.TabEngine"] = "Engine & Network",
        ["Settings.TabCategories"] = "Smart Categories",
        ["Settings.TabExtension"] = "Extension Hub",
        ["Settings.TabSystem"] = "UI & System",
        ["Settings.Save"] = "Save Settings",
        ["Settings.Saved"] = "Settings saved!",

        ["Transfer.Title"] = "Live Transfer Progress",
        ["Transfer.TabStatus"] = "Status",
        ["Transfer.TabSpeed"] = "Speed Limit",
        ["Transfer.TabPost"] = "Completion",
        ["Transfer.PinOnTop"] = "Pin on Top",
        ["Transfer.OpenMain"] = "Open Main Studio",
        ["Transfer.Close"] = "Close",
        ["Transfer.AutoOpenFile"] = "Automatically open file when completed",
        ["Transfer.AutoOpenFolder"] = "Automatically open folder when completed",
        ["Transfer.AutoClose"] = "Automatically close this window when completed",

        ["Power.Title"] = "SYSTEM POWER SAFETY COUNTDOWN",
        ["Power.Cancel"] = "Cancel Power Action",
        ["Updater.BannerTitle"] = "New version available",
        ["Updater.ViewBtn"] = "View & Update",
        ["Updater.UpdateNow"] = "Update Now",
        ["Updater.Skip"] = "Skip Version",
        ["Updater.Later"] = "Later",
        ["Updater.UpToDate"] = "You are on the latest version!",

        ["Delete.Title"] = "Confirm Delete Task",
        ["Delete.DeleteDisk"] = "Permanently delete downloaded file on disk",
        ["Delete.Confirm"] = "Delete",
        ["Delete.Cancel"] = "Cancel",

        ["Tray.Open"] = "Open Min Downloader",
        ["Tray.ResumeAll"] = "Resume All",
        ["Tray.PauseAll"] = "Pause All",
        ["Tray.MiniDropzone"] = "Show / Hide Mini Dropzone",
        ["Tray.CheckUpdate"] = "Check for Updates...",
        ["Tray.Quit"] = "Quit Completely",

        ["Mini.DropHere"] = "Drop URL Here",
        ["Mini.IdleReady"] = "Ready for links",
        ["Mini.ActiveUnit"] = "active",

        ["Filter.All"] = "All",
        ["Filter.Active"] = "Active",
        ["Filter.Paused"] = "Paused",
        ["Filter.Failed"] = "Failed",
        ["Filter.Queued"] = "Queued",
        ["Filter.Completed"] = "Done",
        ["Sort.Date"] = "Newest",
        ["Sort.Name"] = "Name",
        ["Sort.Size"] = "Size",
        ["Sort.Progress"] = "Progress",
        ["Sort.Speed"] = "Speed",
        ["Sort.Status"] = "Status",
        ["Action.ClearCompleted"] = "Clear Done",
        ["Action.RetryFailed"] = "Retry Failed",
        ["Action.Import"] = "Import List",
        ["Action.Export"] = "Export List",
        ["Action.EditProperties"] = "Properties / Edit",
        ["Action.CopyUrl"] = "Copy URL",
        ["Action.AssignQueue"] = "Assign Queue",
        ["Action.ScanDefender"] = "Scan with Defender",
        ["Action.ExtractZip"] = "Extract ZIP",
        ["Media.InstallFfmpeg"] = "Install FFmpeg (1-Click)",
        ["Media.UpdateYtdlp"] = "Update yt-dlp",
        ["Media.PlaylistSelectAll"] = "Select All",
        ["Media.PlaylistSelectNone"] = "Clear",
        ["Media.DownloadSelected"] = "Download Selected",
        ["Settings.TabMedia"] = "Media & Tools",
        ["Settings.TabSecurity"] = "Security & Data",
        ["Transfer.TabLogs"] = "Logs",
        ["Transfer.Minimize"] = "Minimize",
        ["Palette.SearchPlaceholder"] = "Search commands or download tasks...",
    };
}
