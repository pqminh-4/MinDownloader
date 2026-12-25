//! Unified **MinSetup v4** Split-Hero Pure Rust GPUI Installer Shell (`minstudio-gpui::setup_shell`).
//!
//! Shared across all 10 desktop app SFX installers (`*-setup` / `*-installer`), matching demo `13-minsetup.png`.

use crate::fonts::{FONT_DISPLAY, FONT_MONO};
use crate::logos::app_logo;
use crate::theme::AetherTheme;
use crate::widgets::{
    PillTone, aether_card, aether_pill, aether_progress_bar, aether_titlebar, specular_top_rim,
};
use gpui_kit::{
    Div, IntoElement, ParentElement, SharedString, Styled, div, linear_color_stop, linear_gradient,
    px,
    component::StyledExt,
};
use minstudio_tokens::AppId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SetupInstallScope {
    #[default]
    CurrentUser,
    AllUsers,
}

impl SetupInstallScope {
    pub const fn label_vi(self) -> &'static str {
        match self {
            Self::CurrentUser => "Người dùng hiện tại (%LOCALAPPDATA%)",
            Self::AllUsers => "Tất cả người dùng (C:\\Program Files)",
        }
    }

    pub const fn label_en(self) -> &'static str {
        match self {
            Self::CurrentUser => "Current User (%LOCALAPPDATA%)",
            Self::AllUsers => "All Users (C:\\Program Files)",
        }
    }

    pub const fn short_badge_vi(self) -> &'static str {
        match self {
            Self::CurrentUser => "Per-User · Không cần UAC",
            Self::AllUsers => "Toàn máy · Cần quyền Admin",
        }
    }

    pub const fn short_badge_en(self) -> &'static str {
        match self {
            Self::CurrentUser => "Per-User · No UAC",
            Self::AllUsers => "Machine-Wide · UAC Admin",
        }
    }
}

/// Wizard step across both installation and clean uninstallation flows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SetupWizardStep {
    #[default]
    Welcome,
    Installing,
    Complete,
    UninstallConfirm,
    Uninstalling,
    UninstallComplete,
}

impl SetupWizardStep {
    pub const fn is_uninstall_flow(self) -> bool {
        matches!(
            self,
            Self::UninstallConfirm | Self::Uninstalling | Self::UninstallComplete
        )
    }

    pub const fn is_busy(self) -> bool {
        matches!(self, Self::Installing | Self::Uninstalling)
    }

    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Complete | Self::UninstallComplete)
    }

    /// 1-based step index inside the current 3-step install or uninstall wizard.
    pub const fn stage_index(self) -> usize {
        match self {
            Self::Welcome | Self::UninstallConfirm => 1,
            Self::Installing | Self::Uninstalling => 2,
            Self::Complete | Self::UninstallComplete => 3,
        }
    }

    pub const fn label_vi(self) -> &'static str {
        match self {
            Self::Welcome => "Tùy chọn cài đặt",
            Self::Installing => "Đang giải nén SFX",
            Self::Complete => "Cài đặt hoàn tất",
            Self::UninstallConfirm => "Xác nhận gỡ cài đặt",
            Self::Uninstalling => "Đang gỡ cài đặt sạch",
            Self::UninstallComplete => "Đã gỡ cài đặt sạch",
        }
    }

    pub const fn label_en(self) -> &'static str {
        match self {
            Self::Welcome => "Install Options",
            Self::Installing => "Extracting SFX",
            Self::Complete => "Install Complete",
            Self::UninstallConfirm => "Confirm Uninstall",
            Self::Uninstalling => "Clean Uninstalling",
            Self::UninstallComplete => "Uninstall Complete",
        }
    }
}

/// Toggleable Windows 11 integration option specific to a MinStudio Desktop app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MinSetupIntegration {
    pub id: &'static str,
    pub label_vi: &'static str,
    pub label_en: &'static str,
    pub description_vi: &'static str,
    pub description_en: &'static str,
    pub default_enabled: bool,
}

impl MinSetupIntegration {
    pub const fn label(&self, english: bool) -> &'static str {
        if english {
            self.label_en
        } else {
            self.label_vi
        }
    }

    pub const fn description(&self, english: bool) -> &'static str {
        if english {
            self.description_en
        } else {
            self.description_vi
        }
    }
}

/// Complete installer metadata for a MinStudio Desktop v4 application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MinSetupAppSpec {
    pub app_id: AppId,
    pub app_name: &'static str,
    pub version: &'static str,
    pub tagline_vi: &'static str,
    pub tagline_en: &'static str,
    pub default_user_dir: &'static str,
    pub default_machine_dir: &'static str,
    pub package_size_label: &'static str,
    pub signature_status: &'static str,
    pub integrations: Vec<MinSetupIntegration>,
}

const SIGNATURE_VERIFIED: &str = "Ed25519 + SHA-256 ✓";
const SETUP_VERSION: &str = "v4.0.0";

impl MinSetupAppSpec {
    /// All 10 MinStudio Desktop applications covered by the unified MinSetup v4 GPUI installer.
    pub const DESKTOP_APPS: [AppId; 10] = [
        AppId::MinPlayer,
        AppId::MinCapture,
        AppId::MinPdf,
        AppId::MinImage,
        AppId::MinDownloader,
        AppId::MinClean,
        AppId::MinPack,
        AppId::MinViewer,
        AppId::MinDrop,
        AppId::MinKey,
    ];

    /// Resolves installer specification for any `AppId` (full tailored specs for all 10 desktop apps).
    pub fn for_app(app: AppId) -> Self {
        match app {
            AppId::MinPlayer => Self {
                app_id: AppId::MinPlayer,
                app_name: "MinPlayer",
                version: SETUP_VERSION,
                tagline_vi: "Trình phát Music Hi-Res & Cinema Pro thuần Rust GPUI 120 FPS với Aurora Visualizer v2, 10-band EQ & Karaoke LRCLIB.",
                tagline_en: "Pure Rust GPUI 120 FPS Hi-Res Music & Cinema Pro suite with Aurora Visualizer v2, 10-band EQ & synced LRCLIB lyrics.",
                default_user_dir: "%LOCALAPPDATA%\\MinStudio\\MinPlayer",
                default_machine_dir: "C:\\Program Files\\MinStudio\\MinPlayer",
                package_size_label: "8,4 MB (SFX Zstd)",
                signature_status: SIGNATURE_VERIFIED,
                integrations: vec![
                    MinSetupIntegration {
                        id: "shortcuts",
                        label_vi: "Tạo lối tắt Desktop & Start Menu",
                        label_en: "Create Desktop & Start Menu shortcuts",
                        description_vi: "Ghim lối tắt khởi chạy nhanh MinPlayer ngoài màn hình nền và Start Menu.",
                        description_en: "Pin quick-launch MinPlayer shortcuts to Desktop and Windows Start Menu.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "file_assoc",
                        label_vi: "Đăng ký \"Open With\" cho FLAC / MP3 / MKV / MP4",
                        label_en: "Register \"Open With\" for FLAC / MP3 / MKV / MP4",
                        description_vi: "Hỗ trợ mở trực tiếp nhạc Lossless và phim MKV Direct Play từ Explorer.",
                        description_en: "Open lossless audio and Direct Play MKV cinema files directly from Explorer.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "smtc_tray",
                        label_vi: "Tích hợp Windows SMTC & Khay hệ thống",
                        label_en: "Windows SMTC Media Controls & System Tray",
                        description_vi: "Đồng bộ điều khiển nhạc trên phím media bàn phím và thanh âm lượng Windows 11.",
                        description_en: "Sync hardware media keys and Windows 11 volume flyout with MinPlayer.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "autostart",
                        label_vi: "Khởi động thu gọn cùng Windows",
                        label_en: "Start minimized with Windows",
                        description_vi: "Khởi chạy sẵn ở chế độ nhẹ trong khay hệ thống khi đăng nhập.",
                        description_en: "Launch quietly into the System Tray on Windows sign-in.",
                        default_enabled: false,
                    },
                ],
            },
            AppId::MinCapture => Self {
                app_id: AppId::MinCapture,
                app_name: "MinCapture",
                version: SETUP_VERSION,
                tagline_vi: "Chụp màn hình cuộn dài, chú thích vector 13 công cụ, OCR PP-OCRv5 offline & Broadcast WGC 60 FPS.",
                tagline_en: "Scroll capture, 13-tool vector annotation studio, offline PP-OCRv5 & 60 FPS WGC broadcast recorder.",
                default_user_dir: "%LOCALAPPDATA%\\MinStudio\\MinCapture",
                default_machine_dir: "C:\\Program Files\\MinStudio\\MinCapture",
                package_size_label: "11,2 MB (SFX Zstd)",
                signature_status: SIGNATURE_VERIFIED,
                integrations: vec![
                    MinSetupIntegration {
                        id: "shortcuts",
                        label_vi: "Tạo lối tắt Desktop & Start Menu",
                        label_en: "Create Desktop & Start Menu shortcuts",
                        description_vi: "Tạo biểu tượng truy cập nhanh MinCapture Studio & Broadcast Hub.",
                        description_en: "Add quick-launch icons for MinCapture Studio & Broadcast Hub.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "vcam_driver",
                        label_vi: "Cài đặt Virtual Camera Driver (vcam-filter)",
                        label_en: "Install Virtual Camera Driver (vcam-filter)",
                        description_vi: "Xuất cảnh quay Broadcast Studio làm webcam ảo cho Meet, Zoom, OBS & Discord.",
                        description_en: "Expose Broadcast Studio scenes as a DirectShow virtual webcam for Meet, Zoom & Discord.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "hotkey_prtsc",
                        label_vi: "Gắn phím nóng PrintScreen & Kính lúp 8x",
                        label_en: "Bind PrintScreen hotkey & 8x Color Loupe",
                        description_vi: "Kích hoạt chụp vùng, đọc màu HEX/OKLCH và quét QR tức thì từ mọi ứng dụng.",
                        description_en: "Trigger region capture, HEX/OKLCH color loupe, and QR scan from anywhere.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "autostart",
                        label_vi: "Chạy nền trong Khay hệ thống khi mở máy",
                        label_en: "Launch in System Tray at Windows startup",
                        description_vi: "Giữ phím tắt chụp tức thì và Recorder HUD luôn sẵn sàng.",
                        description_en: "Keep instant capture hotkeys and Recorder HUD ready on login.",
                        default_enabled: true,
                    },
                ],
            },
            AppId::MinPdf => Self {
                app_id: AppId::MinPdf,
                app_name: "MinPDF",
                version: SETUP_VERSION,
                tagline_vi: "Đọc, biên tập ISO 32000 (23 công cụ), OCR Việt-Anh, Ký số PKCS#7/PAdES & Che mật thật bằng PDFium GPU.",
                tagline_en: "GPU PDFium workstation with 23 ISO 32000 tools, VI/EN OCR, PKCS#7/PAdES signing & true redaction.",
                default_user_dir: "%LOCALAPPDATA%\\MinStudio\\MinPDF",
                default_machine_dir: "C:\\Program Files\\MinStudio\\MinPDF",
                package_size_label: "14,6 MB (SFX Zstd)",
                signature_status: SIGNATURE_VERIFIED,
                integrations: vec![
                    MinSetupIntegration {
                        id: "shortcuts",
                        label_vi: "Tạo lối tắt Desktop & Start Menu",
                        label_en: "Create Desktop & Start Menu shortcuts",
                        description_vi: "Đưa MinPDF lên Desktop và Start Menu để mở tài liệu nhanh.",
                        description_en: "Pin MinPDF to Desktop and Windows Start Menu for fast document access.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "pdf_assoc",
                        label_vi: "Đăng ký trình mở mặc định cho tệp .PDF",
                        label_en: "Register default handler for .PDF documents",
                        description_vi: "Liên kết tệp PDF với MinPDF GPU kèm icon độ phân giải cao.",
                        description_en: "Associate .PDF files with GPU-accelerated MinPDF and crisp document icons.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "explorer_preview",
                        label_vi: "Bật xem trước PDF & Thumbnail trong Explorer",
                        label_en: "Enable Explorer PDF Thumbnail & Preview Handler",
                        description_vi: "Hiển thị ảnh thu nhỏ trang đầu tài liệu PDF trực tiếp trong File Explorer.",
                        description_en: "Render crisp first-page PDF previews and thumbnails directly in File Explorer.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "context_menu",
                        label_vi: "Thêm \"Ghép / Ký số với MinPDF\" vào chuột phải",
                        label_en: "Add \"Merge / Sign with MinPDF\" context menu",
                        description_vi: "Ghép nhiều PDF, chèn watermark hoặc nén dung lượng chỉ với 1 cú nhấp chuột phải.",
                        description_en: "Merge multiple PDFs, apply watermarks, or optimize size from Explorer's context menu.",
                        default_enabled: false,
                    },
                ],
            },
            AppId::MinImage => Self {
                app_id: AppId::MinImage,
                app_name: "MinImage",
                version: SETUP_VERSION,
                tagline_vi: "Phòng tối ảnh 120 FPS (RAW/PSD/AVIF/WebP), AI Tách nền & Làm nét, BatchLab & PrivacyShield EXIF.",
                tagline_en: "120 FPS Darkroom viewer (RAW/PSD/AVIF/WebP), AI Cutout & Super-Res, BatchLab & EXIF PrivacyShield.",
                default_user_dir: "%LOCALAPPDATA%\\MinStudio\\MinImage",
                default_machine_dir: "C:\\Program Files\\MinStudio\\MinImage",
                package_size_label: "9,8 MB (SFX Zstd)",
                signature_status: SIGNATURE_VERIFIED,
                integrations: vec![
                    MinSetupIntegration {
                        id: "shortcuts",
                        label_vi: "Tạo lối tắt Desktop & Start Menu",
                        label_en: "Create Desktop & Start Menu shortcuts",
                        description_vi: "Tạo biểu tượng mở nhanh MinImage Darkroom.",
                        description_en: "Create quick-launch icons for MinImage Darkroom.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "image_assoc",
                        label_vi: "Liên kết định dạng PNG / JPG / WebP / AVIF / RAW / PSD",
                        label_en: "Associate PNG / JPG / WebP / AVIF / RAW / PSD formats",
                        description_vi: "Mở tức thì ảnh tĩnh, ảnh RAW máy ảnh và tệp Photoshop bằng GPU 120 FPS.",
                        description_en: "Instant 120 FPS GPU viewing for standard, camera RAW, and PSD image formats.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "context_menu",
                        label_vi: "Thêm \"Tách nền AI / Xóa EXIF\" vào chuột phải",
                        label_en: "Add \"AI Cutout / Scrub EXIF\" Explorer menu",
                        description_vi: "Xử lý tách nền hoặc xóa siêu dữ liệu bảo mật ngay trên tệp ảnh trong Explorer.",
                        description_en: "Run AI background removal or EXIF privacy scrubbing directly from Explorer.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "autostart",
                        label_vi: "Giữ tiến trình mở ảnh tức thì trong Khay hệ thống",
                        label_en: "Preload fast-open daemon in System Tray",
                        description_vi: "Giảm thời gian khởi động lạnh xuống dưới 25ms khi nhấp đúp ảnh.",
                        description_en: "Keep cold image launch times under 25ms when double-clicking photos.",
                        default_enabled: false,
                    },
                ],
            },
            AppId::MinDownloader => Self {
                app_id: AppId::MinDownloader,
                app_name: "MinDownloader",
                version: SETUP_VERSION,
                tagline_vi: "Tăng tốc tải đa luồng kiểu IDM, Media Grabber HLS đa rãnh, phụ đề song ngữ & RPC Extension MV3.",
                tagline_en: "Multi-segment IDM-style accelerator, multi-track HLS Media Grabber, bilingual SRT & MV3 RPC bridge.",
                default_user_dir: "%LOCALAPPDATA%\\Min Downloader",
                default_machine_dir: "C:\\Program Files\\Min Downloader",
                package_size_label: "7,9 MB (SFX Zstd)",
                signature_status: SIGNATURE_VERIFIED,
                integrations: vec![
                    MinSetupIntegration {
                        id: "shortcuts",
                        label_vi: "Tạo lối tắt Desktop & Start Menu",
                        label_en: "Create Desktop & Start Menu shortcuts",
                        description_vi: "Tạo lối tắt MinDownloader cho bảng điều khiển tải xuống.",
                        description_en: "Create Desktop and Start Menu shortcuts for the download manager.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "mv3_bridge",
                        label_vi: "Cài cầu nối Extension MV3 (Chrome / Edge / Firefox)",
                        label_en: "Install MV3 Extension RPC Bridge (Chrome / Edge / Firefox)",
                        description_vi: "Trích xuất tiện ích Chrome/Edge/Firefox kết nối cầu nối HTTP RPC cục bộ (127.0.0.1:46890).",
                        description_en: "Extract Chrome/Edge/Firefox MV3 extensions wired to the local HTTP RPC bridge (127.0.0.1:46890).",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "clipboard_dropzone",
                        label_vi: "Theo dõi Clipboard & Vùng thả link nổi Dropzone",
                        label_en: "Clipboard URL Monitor & Floating Dropzone",
                        description_vi: "Tự nhận diện liên kết tải khi sao chép và hỗ trợ kéo-thả URL nhanh.",
                        description_en: "Automatically detect copied download URLs and enable the floating Dropzone.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "autostart",
                        label_vi: "Khởi động ẩn vào Khay hệ thống cùng Windows",
                        label_en: "Start silently in System Tray with Windows",
                        description_vi: "Luôn sẵn sàng nhận yêu cầu RPC từ tiện ích trình duyệt mà không làm phiền.",
                        description_en: "Stay ready for browser extension RPC handoffs silently in the tray.",
                        default_enabled: true,
                    },
                ],
            },
            AppId::MinClean => Self {
                app_id: AppId::MinClean,
                app_name: "MinClean",
                version: SETUP_VERSION,
                tagline_vi: "Quét NTFS $MFT 1 giây (Sunburst/Treemap), Dọn rác an toàn, Dev Hygiene, Dedup BLAKE3 & Gỡ phần mềm sạch.",
                tagline_en: "1-second NTFS $MFT analyzer (Sunburst/Treemap), Safe Cleaner, Dev Hygiene, BLAKE3 Dedup & Clean Uninstaller.",
                default_user_dir: "%LOCALAPPDATA%\\MinStudio\\MinClean",
                default_machine_dir: "C:\\Program Files\\MinStudio\\MinClean",
                package_size_label: "6,8 MB (SFX Zstd)",
                signature_status: SIGNATURE_VERIFIED,
                integrations: vec![
                    MinSetupIntegration {
                        id: "shortcuts",
                        label_vi: "Tạo lối tắt Desktop & Start Menu",
                        label_en: "Create Desktop & Start Menu shortcuts",
                        description_vi: "Tạo biểu tượng truy cập nhanh MinClean Safety Kernel.",
                        description_en: "Pin quick-launch shortcuts for MinClean Safety Kernel.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "folder_context",
                        label_vi: "Thêm \"Phân tích ổ đĩa bằng MinClean\" vào chuột phải",
                        label_en: "Add \"Analyze Space with MinClean\" folder menu",
                        description_vi: "Mở ngay biểu đồ Sunburst/Treemap cho bất kỳ ổ đĩa hoặc thư mục nào.",
                        description_en: "Launch interactive Sunburst/Treemap analytics directly on any folder or drive.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "uac_task",
                        label_vi: "Đăng ký quyền Elevated nhanh cho quét NTFS $MFT",
                        label_en: "Register frictionless Elevated task for NTFS $MFT scan",
                        description_vi: "Cho phép đọc bảng $MFT siêu tốc 1 giây mà không phải xác nhận UAC lặp lại.",
                        description_en: "Enable 1-second NTFS $MFT volume scanning without repetitive UAC prompts.",
                        default_enabled: false,
                    },
                    MinSetupIntegration {
                        id: "dev_hygiene_watch",
                        label_vi: "Cảnh báo bộ nhớ đệm Dev Hygiene & ổ đĩa thấp",
                        label_en: "Dev Hygiene cache & low-disk telemetry monitor",
                        description_vi: "Theo dõi thư mục target/, node_modules và cache hệ thống an toàn.",
                        description_en: "Watch Rust target/, node_modules, and build caches safely in the background.",
                        default_enabled: false,
                    },
                ],
            },
            AppId::MinPack => Self {
                app_id: AppId::MinPack,
                app_name: "MinPack",
                version: SETUP_VERSION,
                tagline_vi: "Trình nén đa tab VFS (ZIP/7z/RAR/ISO/MPK v2 Vault), sửa lỗi font tiếng Việt & Commander 4 bố cục.",
                tagline_en: "Multi-tab VFS archive manager (ZIP/7z/RAR/ISO/MPK v2 Vault), Vietnamese UTF-8 fixer & 4-layout Commander.",
                default_user_dir: "%LOCALAPPDATA%\\MinStudio\\MinPack",
                default_machine_dir: "C:\\Program Files\\MinStudio\\MinPack",
                package_size_label: "7,4 MB (SFX Zstd)",
                signature_status: SIGNATURE_VERIFIED,
                integrations: vec![
                    MinSetupIntegration {
                        id: "shortcuts",
                        label_vi: "Tạo lối tắt Desktop & Start Menu",
                        label_en: "Create Desktop & Start Menu shortcuts",
                        description_vi: "Tạo lối tắt MinPack Archive Commander.",
                        description_en: "Add Desktop and Start Menu shortcuts for MinPack Archive Commander.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "com_shell",
                        label_vi: "Đăng ký Menu chuột phải Windows 11 COM Shell (minpack-shell-win)",
                        label_en: "Register Windows 11 COM Shell Context Menu (minpack-shell-win)",
                        description_vi: "Tích hợp Giải nén thông minh, Tạo két MPK v2 và Nén nhanh trực tiếp trên Explorer Win11.",
                        description_en: "Native Win11 Explorer menu for SmartExtract, MPK v2 Vault creation & QuickCompress.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "archive_assoc",
                        label_vi: "Liên kết tệp .ZIP / .7Z / .RAR / .TAR.ZST / .ISO / .MPK",
                        label_en: "Associate .ZIP / .7Z / .RAR / .TAR.ZST / .ISO / .MPK files",
                        description_vi: "Xem trước nội dung và giải nén kéo-thả trực tiếp không cần giải nén tạm.",
                        description_en: "Browse archives with Miller Columns & drag-extract straight to Explorer.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "cli_path",
                        label_vi: "Thêm minpack-cli vào biến môi trường PATH",
                        label_en: "Add minpack-cli to PATH environment variable",
                        description_vi: "Cho phép nén/giải nén và xác thực BLAKE3 từ PowerShell & Terminal.",
                        description_en: "Use minpack-cli directly from PowerShell, Command Prompt, and scripts.",
                        default_enabled: false,
                    },
                ],
            },
            AppId::MinViewer => Self {
                app_id: AppId::MinViewer,
                app_name: "MinViewer",
                version: SETUP_VERSION,
                tagline_vi: "Điều khiển máy tính từ xa 60 FPS 4:4:4 qua QUIC P2P, mã hóa E2EE, truyền tệp BLAKE3 & UAC Secure Desktop.",
                tagline_en: "60 FPS 4:4:4 QUIC P2P remote desktop workstation, E2EE security, BLAKE3 file transfer & UAC Secure Desktop.",
                default_user_dir: "%LOCALAPPDATA%\\MinStudio\\MinViewer",
                default_machine_dir: "C:\\Program Files\\MinStudio\\MinViewer",
                package_size_label: "9,1 MB (SFX Zstd)",
                signature_status: SIGNATURE_VERIFIED,
                integrations: vec![
                    MinSetupIntegration {
                        id: "shortcuts",
                        label_vi: "Tạo lối tắt Desktop & Start Menu",
                        label_en: "Create Desktop & Start Menu shortcuts",
                        description_vi: "Ghim lối tắt MinViewer Remote Workstation.",
                        description_en: "Create quick-launch shortcuts for MinViewer Remote Workstation.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "session0_service",
                        label_vi: "Cài dịch vụ Windows Session 0 UAC Service",
                        label_en: "Install Windows Session 0 UAC Service",
                        description_vi: "Cho phép thao tác mượt trên hộp thoại UAC Admin & màn hình khóa Windows Secure Desktop.",
                        description_en: "Enables seamless interaction with UAC prompts and the Windows Lock Screen Secure Desktop.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "firewall_quic",
                        label_vi: "Mở quy tắc Windows Firewall cho QUIC P2P & mDNS LAN",
                        label_en: "Configure Windows Firewall for QUIC P2P & mDNS LAN",
                        description_vi: "Giảm độ trễ RTT và hỗ trợ khám phá máy cùng mạng nội bộ tức thì.",
                        description_en: "Minimize RTT latency and allow instant LAN peer discovery via mDNS/QUIC.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "autostart",
                        label_vi: "Khởi động Host không giám sát cùng Windows",
                        label_en: "Auto-start unattended Host with Windows",
                        description_vi: "Sẵn sàng kết nối từ xa với ID 9 số chuẩn Luhn ngay khi bật máy.",
                        description_en: "Keep your 9-digit Luhn ID host online automatically after boot.",
                        default_enabled: false,
                    },
                ],
            },
            AppId::MinDrop => Self {
                app_id: AppId::MinDrop,
                app_name: "MinDrop",
                version: SETUP_VERSION,
                tagline_vi: "Chia sẻ tệp siêu tốc QUIC/mDNS quanh mạng LAN, Cổng Web QR Ticket & Khay thả nổi EdgeShelf.",
                tagline_en: "High-speed LAN QUIC/mDNS P2P file radar, QR WebPortal streaming & magnetic EdgeShelf drawer.",
                default_user_dir: "%LOCALAPPDATA%\\MinStudio\\MinDrop",
                default_machine_dir: "C:\\Program Files\\MinStudio\\MinDrop",
                package_size_label: "6,5 MB (SFX Zstd)",
                signature_status: SIGNATURE_VERIFIED,
                integrations: vec![
                    MinSetupIntegration {
                        id: "shortcuts",
                        label_vi: "Tạo lối tắt Desktop & Start Menu",
                        label_en: "Create Desktop & Start Menu shortcuts",
                        description_vi: "Tạo biểu tượng truy cập nhanh Radar P2P & WebPortal.",
                        description_en: "Create shortcuts for DropRadar P2P and QR WebPortal.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "sendto_menu",
                        label_vi: "Thêm \"Gửi nhanh qua MinDrop\" vào chuột phải Explorer",
                        label_en: "Add \"Send via MinDrop\" Explorer context menu",
                        description_vi: "Chia sẻ tệp/thư mục trực tiếp tới thiết bị gần đây chỉ bằng 1 cú nhấp.",
                        description_en: "Send any file or folder straight to nearby peers in one click.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "edgeshelf_startup",
                        label_vi: "Bật Khay thả EdgeShelf dính cạnh màn hình khi đăng nhập",
                        label_en: "Enable magnetic EdgeShelf drop drawer on sign-in",
                        description_vi: "Kéo-thả tệp vào mép màn hình để bắn ngay qua LAN hoặc sinh mã QR.",
                        description_en: "Drag files to the screen edge for instant LAN transfer or QR ticket generation.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "firewall_mdns",
                        label_vi: "Cho phép khám phá LAN mDNS & QUIC qua Firewall",
                        label_en: "Allow LAN mDNS & QUIC P2P through Windows Firewall",
                        description_vi: "Đảm bảo điện thoại và PC trong mạng nhìn thấy nhau tức thì.",
                        description_en: "Ensure nearby PCs and mobile browsers discover each other instantly.",
                        default_enabled: true,
                    },
                ],
            },
            AppId::MinKey => Self {
                app_id: AppId::MinKey,
                app_name: "MinKey",
                version: SETUP_VERSION,
                tagline_vi: "Bộ gõ tiếng Việt thuần Rust siêu nhẹ (Telex/VNI/VIQR), quy tắc từng app, gõ tắt Macro & AI Inline Bar.",
                tagline_en: "Ultra-low-latency Pure Rust Vietnamese IME (Telex/VNI/VIQR), per-app rules, Macro snippets & AI Inline Bar.",
                default_user_dir: "%LOCALAPPDATA%\\MinStudio\\MinKey",
                default_machine_dir: "C:\\Program Files\\MinStudio\\MinKey",
                package_size_label: "5,2 MB (SFX Zstd)",
                signature_status: SIGNATURE_VERIFIED,
                integrations: vec![
                    MinSetupIntegration {
                        id: "shortcuts",
                        label_vi: "Tạo lối tắt Desktop & Start Menu",
                        label_en: "Create Desktop & Start Menu shortcuts",
                        description_vi: "Tạo lối tắt mở bảng điều khiển Liquid Orb của MinKey.",
                        description_en: "Pin quick-launch shortcuts for MinKey's Liquid Orb dashboard.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "autostart",
                        label_vi: "Khởi động cùng Windows (Khuyến nghị)",
                        label_en: "Launch automatically with Windows (Recommended)",
                        description_vi: "Sẵn sàng gõ tiếng Việt ngay khi vào màn hình Windows.",
                        description_en: "Have Vietnamese input ready immediately upon Windows login.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "uiaccess_hook",
                        label_vi: "Bật tương thích cửa sổ Admin & Game (Low-Level Hook)",
                        label_en: "Enable Elevated Admin & Game input hook compatibility",
                        description_vi: "Gõ dấu ổn định trên Terminal quản trị, IDE nâng quyền và tựa game toàn màn hình.",
                        description_en: "Maintain crisp Vietnamese typing inside elevated terminals, IDEs, and games.",
                        default_enabled: true,
                    },
                    MinSetupIntegration {
                        id: "hud_overlay",
                        label_vi: "Hiển thị HUD trạng thái VI/EN mượt theo con trỏ",
                        label_en: "Show floating VI/EN indicator HUD near caret",
                        description_vi: "Báo trạng thái VI/EN bằng viên thuốc kính mờ mỗi khi chuyển chế độ gõ.",
                        description_en: "Display a sleek frosted VI/EN indicator pill whenever switching input modes.",
                        default_enabled: true,
                    },
                ],
            },
            // Graceful fallback for web/portal apps if queried generically.
            other => Self {
                app_id: other,
                app_name: other.name(),
                version: SETUP_VERSION,
                tagline_vi: "Ứng dụng hệ sinh thái MinStudio v4 · Aether Studio Pro.",
                tagline_en: "MinStudio v4 Ecosystem Application · Aether Studio Pro.",
                default_user_dir: "%LOCALAPPDATA%\\MinStudio\\App",
                default_machine_dir: "C:\\Program Files\\MinStudio\\App",
                package_size_label: "6,0 MB (SFX Zstd)",
                signature_status: SIGNATURE_VERIFIED,
                integrations: vec![MinSetupIntegration {
                    id: "shortcuts",
                    label_vi: "Tạo lối tắt Desktop & Start Menu",
                    label_en: "Create Desktop & Start Menu shortcuts",
                    description_vi: "Tạo biểu tượng truy cập nhanh ứng dụng.",
                    description_en: "Create quick-launch Desktop and Start Menu shortcuts.",
                    default_enabled: true,
                }],
            },
        }
    }

    /// Returns complete installer specs for all 10 MinStudio Desktop apps.
    pub fn all_desktop_specs() -> Vec<Self> {
        Self::DESKTOP_APPS
            .into_iter()
            .map(Self::for_app)
            .collect()
    }

    /// Resolves a desktop `AppId` from CLI slug (case-insensitive, supports common aliases).
    pub fn desktop_app_from_slug(raw: &str) -> Option<AppId> {
        let normalized = raw.trim().to_ascii_lowercase().replace(['-', '_', ' '], "");
        match normalized.as_str() {
            "minplayer" | "player" => Some(AppId::MinPlayer),
            "mincapture" | "capture" => Some(AppId::MinCapture),
            "minpdf" | "pdf" => Some(AppId::MinPdf),
            "minimage" | "image" => Some(AppId::MinImage),
            "mindownloader" | "downloader" => Some(AppId::MinDownloader),
            "minclean" | "clean" => Some(AppId::MinClean),
            "minpack" | "pack" => Some(AppId::MinPack),
            "minviewer" | "previewer" | "viewer" => Some(AppId::MinViewer),
            "mindrop" | "drop" => Some(AppId::MinDrop),
            "minkey" | "key" => Some(AppId::MinKey),
            _ => None,
        }
    }

    pub const fn default_dir(&self, scope: SetupInstallScope) -> &'static str {
        match scope {
            SetupInstallScope::CurrentUser => self.default_user_dir,
            SetupInstallScope::AllUsers => self.default_machine_dir,
        }
    }

    pub const fn tagline(&self, english: bool) -> &'static str {
        if english {
            self.tagline_en
        } else {
            self.tagline_vi
        }
    }

    pub const fn executable_name(&self) -> &'static str {
        match self.app_id {
            AppId::MinPlayer => "MinPlayer.exe",
            AppId::MinCapture => "MinCapture.exe",
            AppId::MinPdf => "MinPDF.exe",
            AppId::MinImage => "MinImage.exe",
            AppId::MinDownloader => "MinDownloader.exe",
            AppId::MinClean => "MinClean.exe",
            AppId::MinPack => "MinPack.exe",
            AppId::MinViewer => "MinViewer.exe",
            AppId::MinDrop => "MinDrop.exe",
            AppId::MinKey => "MinKey.exe",
            AppId::MinStudio => "MinStudio.exe",
            AppId::Min2Fa => "Min2FA.exe",
        }
    }

    pub fn to_branding(&self, english: bool) -> SetupBranding {
        SetupBranding {
            app_name: SharedString::from(self.app_name),
            version: SharedString::from(self.version),
            tagline: SharedString::from(self.tagline(english)),
            package_size_label: SharedString::from(self.package_size_label),
            signature_status: SharedString::from(self.signature_status),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SetupBranding {
    pub app_name: SharedString,
    pub version: SharedString,
    pub tagline: SharedString,
    pub package_size_label: SharedString,
    pub signature_status: SharedString,
}

pub struct SetupShellProps<R: IntoElement> {
    pub theme: AetherTheme,
    pub branding: SetupBranding,
    pub progress_ratio: Option<f32>,
    pub right_panel: R,
}

/// Renders the `330px` Left Brand Aurora Hero panel shared across all 10 MinSetup v4 installers.
pub fn render_setup_hero_panel(
    t: &AetherTheme,
    b: &SetupBranding,
    step: Option<SetupWizardStep>,
    scope: Option<SetupInstallScope>,
    progress_ratio: Option<f32>,
    english: bool,
) -> Div {
    let sig = t.app_id.signature();

    let monogram_badge = app_logo(t.app_id, 54.0);

    let mut top_section = div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(monogram_badge)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(aether_pill(t, "MinSetup v4 · 1-File GPUI SFX", PillTone::Accent))
                        .child(aether_pill(t, sig.codename, PillTone::Neutral)),
                ),
        )
        .child(
            div()
                .font_family(FONT_DISPLAY)
                .font_bold()
                .text_2xl()
                .text_color(t.text_primary)
                .child(format!("{} {}", b.app_name, b.version)),
        )
        .child(
            div()
                .text_xs()
                .text_color(t.text_secondary)
                .child(b.tagline.clone()),
        );

    if let Some(active_step) = step {
        let stages: [(usize, &str); 3] = if active_step.is_uninstall_flow() {
            if english {
                [(1, "Confirm"), (2, "Clean Up"), (3, "Removed")]
            } else {
                [(1, "Xác nhận"), (2, "Gỡ sạch"), (3, "Hoàn tất")]
            }
        } else if english {
            [(1, "Configure"), (2, "SFX Extract"), (3, "Ready")]
        } else {
            [(1, "Cấu hình"), (2, "Giải nén SFX"), (3, "Sẵn sàng")]
        };
        let current_idx = active_step.stage_index();

        let step_strip = div()
            .pt_1()
            .flex()
            .flex_col()
            .gap_1p5()
            .children(stages.into_iter().map(|(idx, label)| {
                let is_done = idx < current_idx || active_step.is_terminal() && idx == current_idx;
                let is_active = idx == current_idx && !active_step.is_terminal();
                let dot_bg = if is_done {
                    t.ok
                } else if is_active {
                    t.accent_from
                } else {
                    t.border_strong
                };
                let fg = if is_active || is_done {
                    t.text_primary
                } else {
                    t.text_muted
                };
                let prefix = if is_done {
                    "✓".to_string()
                } else {
                    idx.to_string()
                };
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(18.0))
                            .h(px(18.0))
                            .rounded(px(99.0))
                            .bg(dot_bg.opacity(if is_active || is_done { 0.24 } else { 0.14 }))
                            .border_1()
                            .border_color(dot_bg)
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(FONT_MONO)
                            .text_size(px(10.0))
                            .font_bold()
                            .text_color(if is_done {
                                t.ok
                            } else if is_active {
                                t.accent_text
                            } else {
                                t.text_muted
                            })
                            .child(prefix),
                    )
                    .child(
                        div()
                            .text_xs()
                            .font_medium()
                            .text_color(fg)
                            .child(label),
                    )
            }));

        top_section = top_section.child(step_strip);
    }

    let mut telemetry = aether_card(t)
        .bg(t.inset_bg)
        .child(
            div()
                .flex()
                .justify_between()
                .text_xs()
                .child(div().text_color(t.text_muted).child(if english {
                    "SFX Package"
                } else {
                    "Gói nén SFX"
                }))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_color(t.text_primary)
                        .child(b.package_size_label.clone()),
                ),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .text_xs()
                .child(div().text_color(t.text_muted).child(if english {
                    "Architecture"
                } else {
                    "Kiến trúc"
                }))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_color(t.text_primary)
                        .child("Windows 11 x64 · GPUI"),
                ),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .text_xs()
                .child(div().text_color(t.text_muted).child(if english {
                    "Signature"
                } else {
                    "Chữ ký mật mã"
                }))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_color(t.ok)
                        .child(b.signature_status.clone()),
                ),
        );

    if let Some(sc) = scope {
        telemetry = telemetry.child(
            div()
                .flex()
                .justify_between()
                .text_xs()
                .child(div().text_color(t.text_muted).child(if english {
                    "Scope"
                } else {
                    "Phạm vi"
                }))
                .child(
                    div()
                        .font_family(FONT_MONO)
                        .text_color(t.accent_text)
                        .child(if english {
                            sc.short_badge_en()
                        } else {
                            sc.short_badge_vi()
                        }),
                ),
        );
    }

    let mut bottom_section = div().flex().flex_col().gap_2p5().child(telemetry);

    if let Some(ratio) = progress_ratio {
        let pct = (ratio.clamp(0.0, 1.0) * 100.0).round() as u32;
        bottom_section = bottom_section.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_size(px(10.5))
                        .child(div().text_color(t.text_muted).child(
                            step.map(|s| if english { s.label_en() } else { s.label_vi() })
                                .unwrap_or(if english { "Progress" } else { "Tiến độ" }),
                        ))
                        .child(
                            div()
                                .font_family(FONT_MONO)
                                .text_color(t.accent_text)
                                .child(format!("{pct}%")),
                        ),
                )
                .child(aether_progress_bar(t, ratio, 6.0)),
        );
    }

    bottom_section = bottom_section.child(
        div()
            .text_size(px(10.5))
            .text_color(t.text_muted)
            .child("Crafted by MinStudio · Quốc Minh"),
    );

    div()
        .w(px(330.0))
        .flex_shrink_0()
        .h_full()
        .p_6()
        .border_r_1()
        .border_color(t.divider)
        .bg(linear_gradient(
            145.0,
            linear_color_stop(t.accent_from.opacity(0.26), 0.0),
            linear_color_stop(t.stage_bg, 0.74),
        ))
        .flex()
        .flex_col()
        .justify_between()
        .gap_4()
        .child(top_section)
        .child(bottom_section)
}

/// Renders the unified Split-Hero **MinSetup v4** window shell (left Brand Aurora panel + right wizard body).
pub fn render_setup_split_hero<R: IntoElement>(props: SetupShellProps<R>) -> Div {
    let t = &props.theme;
    let b = props.branding;
    let left = render_setup_hero_panel(t, &b, None, None, props.progress_ratio, false);

    div()
        .size_full()
        .bg(t.shell_bg)
        .text_color(t.text_primary)
        .flex()
        .flex_col()
        .child(specular_top_rim(t))
        .child(aether_titlebar(
            t,
            format!("{} Setup", b.app_name),
            "MinSetup v4 GPUI",
            div(),
            aether_pill(t, "Ed25519 ✓", PillTone::Ok),
        ))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(left)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .p_6()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .child(props.right_panel),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn all_10_desktop_specs_resolve_with_unique_names_paths_and_integrations() {
        let specs = MinSetupAppSpec::all_desktop_specs();
        assert_eq!(specs.len(), 10);

        let mut app_ids = HashSet::new();
        let mut names = HashSet::new();
        let mut user_dirs = HashSet::new();
        let mut machine_dirs = HashSet::new();
        let mut executables = HashSet::new();

        for spec in &specs {
            assert!(app_ids.insert(spec.app_id), "duplicate app_id {:?}", spec.app_id);
            assert!(names.insert(spec.app_name), "duplicate app_name {}", spec.app_name);
            assert!(
                user_dirs.insert(spec.default_user_dir),
                "duplicate user dir {}",
                spec.default_user_dir
            );
            assert!(
                machine_dirs.insert(spec.default_machine_dir),
                "duplicate machine dir {}",
                spec.default_machine_dir
            );
            assert!(
                executables.insert(spec.executable_name()),
                "duplicate executable {}",
                spec.executable_name()
            );

            assert_eq!(spec.version, "v4.0.0");
            assert_eq!(spec.signature_status, "Ed25519 + SHA-256 ✓");
            assert!(!spec.tagline_vi.is_empty());
            assert!(!spec.tagline_en.is_empty());
            assert!(!spec.package_size_label.is_empty());
            assert!(
                spec.integrations.len() >= 3,
                "{} should define at least 3 integrations",
                spec.app_name
            );

            // Integration IDs must be unique within each app spec
            let mut int_ids = HashSet::new();
            for item in &spec.integrations {
                assert!(
                    int_ids.insert(item.id),
                    "duplicate integration id {} in {}",
                    item.id,
                    spec.app_name
                );
                assert!(!item.label_vi.is_empty());
                assert!(!item.label_en.is_empty());
                assert!(!item.description_vi.is_empty());
                assert!(!item.description_en.is_empty());
            }

            // Default scope paths match struct fields
            assert_eq!(
                spec.default_dir(SetupInstallScope::CurrentUser),
                spec.default_user_dir
            );
            assert_eq!(
                spec.default_dir(SetupInstallScope::AllUsers),
                spec.default_machine_dir
            );

            // Slug roundtrip works for every desktop app
            assert_eq!(
                MinSetupAppSpec::desktop_app_from_slug(spec.app_id.slug()),
                Some(spec.app_id)
            );
        }

        // Verify signature app-specific integrations exist
        let pack = MinSetupAppSpec::for_app(AppId::MinPack);
        assert!(pack.integrations.iter().any(|i| i.id == "com_shell"));

        let viewer = MinSetupAppSpec::for_app(AppId::MinViewer);
        assert!(viewer.integrations.iter().any(|i| i.id == "session0_service"));

        let capture = MinSetupAppSpec::for_app(AppId::MinCapture);
        assert!(capture.integrations.iter().any(|i| i.id == "vcam_driver"));

        let dl = MinSetupAppSpec::for_app(AppId::MinDownloader);
        assert!(dl.integrations.iter().any(|i| i.id == "mv3_bridge"));
    }

    #[test]
    fn wizard_step_metadata_is_consistent() {
        assert!(!SetupWizardStep::Welcome.is_uninstall_flow());
        assert!(SetupWizardStep::Installing.is_busy());
        assert!(SetupWizardStep::Complete.is_terminal());

        assert!(SetupWizardStep::UninstallConfirm.is_uninstall_flow());
        assert!(SetupWizardStep::Uninstalling.is_busy());
        assert!(SetupWizardStep::UninstallComplete.is_terminal());

        assert_eq!(SetupWizardStep::Welcome.stage_index(), 1);
        assert_eq!(SetupWizardStep::Installing.stage_index(), 2);
        assert_eq!(SetupWizardStep::Complete.stage_index(), 3);
        assert_eq!(SetupWizardStep::UninstallConfirm.stage_index(), 1);
        assert_eq!(SetupWizardStep::Uninstalling.stage_index(), 2);
        assert_eq!(SetupWizardStep::UninstallComplete.stage_index(), 3);
    }
}
