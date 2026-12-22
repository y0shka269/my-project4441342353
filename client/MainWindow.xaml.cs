using Haven.Client.Services;
using Microsoft.UI;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using System.Runtime.InteropServices;
using WinRT.Interop;
using WinUIColor = Windows.UI.Color;

namespace Haven.Client;

public sealed partial class MainWindow : Window
{
    private const uint WmNcLButtonDown = 0x00A1;
    private const int HtCaption = 2;
    private readonly DispatcherQueueTimer _windowSaveTimer;
    private bool _compactSidebar;
    private bool _followSystemTheme = true;
    private string _accentPreference = "Coral";
    private string _selectedNavigation = "overview";
    private Grid ShellRoot => (Grid)Content;

    public MainWindow()
    {
        ClientDiagnostics.Write("MainWindow constructor entered; InitializeComponent is starting.");
        try
        {
            InitializeComponent();
        }
        catch (Exception ex)
        {
            ClientDiagnostics.Write("MainWindow.InitializeComponent failed.", ex);
            throw;
        }
        ClientDiagnostics.Write("MainWindow.InitializeComponent completed.");

        Title = "Haven";
        if (AppWindow.Presenter is OverlappedPresenter presenter)
        {
            // Replace the native caption controls with the mirrored traffic-light group in XAML.
            presenter.SetBorderAndTitleBar(false, false);
            presenter.IsResizable = true;
        }

        ShellRoot.ActualThemeChanged += (_, _) =>
        {
            if (_followSystemTheme) ApplyPalette(ShellRoot.ActualTheme == ElementTheme.Light);
            UpdateNavigationSelection();
        };

        var preferences = AppPreferences.Load();
        var width = Math.Clamp(preferences.WindowWidth, 900, 2560);
        var height = Math.Clamp(preferences.WindowHeight, 650, 1800);
        AppWindow.Resize(new Windows.Graphics.SizeInt32(width, height));

        _windowSaveTimer = DispatcherQueue.GetForCurrentThread()!.CreateTimer();
        _windowSaveTimer.Interval = TimeSpan.FromMilliseconds(700);
        _windowSaveTimer.IsRepeating = false;
        _windowSaveTimer.Tick += (_, _) => SaveWindowSize();
        AppWindow.Changed += OnWindowChanged;

        ApplyTheme(preferences.Theme);
        ApplyAccent(preferences.Accent);
        ApplyLanguage();
        ApplyCompactSidebar(preferences.CompactSidebar);

        var startTag = new[] { "overview", "server", "performance", "files", "members" }.Contains(preferences.StartPage)
            ? preferences.StartPage
            : "overview";
        SetNavigationSelection(startTag);
        NavigateToTag(startTag);
    }

    private void OnWindowChanged(AppWindow sender, AppWindowChangedEventArgs args)
    {
        if (!args.DidSizeChange) return;
        if (AppWindow.Presenter is OverlappedPresenter presenter && presenter.State != OverlappedPresenterState.Restored) return;
        _windowSaveTimer.Stop();
        _windowSaveTimer.Start();
    }

    private void SaveWindowSize()
    {
        var size = AppWindow.Size;
        if (size.Width < 900 || size.Height < 650) return;
        var preferences = AppPreferences.Load();
        preferences.WindowWidth = Math.Clamp(size.Width, 900, 2560);
        preferences.WindowHeight = Math.Clamp(size.Height, 650, 1800);
        AppPreferences.Save(preferences);
    }

    internal void ApplyCompactSidebar(bool compact)
    {
        _compactSidebar = compact;
        SidebarColumn.Width = new GridLength(compact ? 68 : 248);

        var labelVisibility = compact ? Visibility.Collapsed : Visibility.Visible;
        SidebarBrandText.Visibility = labelVisibility;
        MenuCaption.Visibility = labelVisibility;
        OverviewLabel.Visibility = labelVisibility;
        ServerLabel.Visibility = labelVisibility;
        PerformanceLabel.Visibility = labelVisibility;
        FilesLabel.Visibility = labelVisibility;
        MembersLabel.Visibility = labelVisibility;
        SettingsLabel.Visibility = labelVisibility;
        LocalHostFooterText.Visibility = labelVisibility;

        CollapseSidebarButton.Content = compact ? "☷" : "☰";
        ToolTipService.SetToolTip(CollapseSidebarButton,
            AppPreferences.Load().Language == "en-US" ? "Collapse / expand sidebar" : "Свернуть / развернуть панель");
    }

    internal void ResetWindowSize()
    {
        var preferences = AppPreferences.Load();
        preferences.WindowWidth = 1280;
        preferences.WindowHeight = 820;
        AppPreferences.Save(preferences);
        AppWindow.Resize(new Windows.Graphics.SizeInt32(1280, 820));
    }

    internal void ApplyTheme(string theme)
    {
        _followSystemTheme = theme is not ("Light" or "Dark");
        ShellRoot.RequestedTheme = theme switch
        {
            "Light" => ElementTheme.Light,
            "Dark" => ElementTheme.Dark,
            _ => ElementTheme.Default
        };

        var isLight = theme == "Light" || (_followSystemTheme && ShellRoot.ActualTheme == ElementTheme.Light);
        ApplyPalette(isLight);
        UpdateNavigationSelection();
    }

    internal void ApplyLanguage()
    {
        Localization.Apply(ShellRoot);
        var english = AppPreferences.Load().Language == "en-US";

        OverviewLabel.Text = english ? "Overview" : "Обзор";
        ServerLabel.Text = english ? "Server" : "Сервер";
        PerformanceLabel.Text = english ? "Performance" : "Производительность";
        FilesLabel.Text = english ? "Files & Worlds" : "Файлы и миры";
        MembersLabel.Text = english ? "Members & Discord" : "Участники и Discord";
        SettingsLabel.Text = english ? "Settings" : "Настройки";
        MenuCaption.Text = english ? "SECTIONS" : "РАЗДЕЛЫ";
        ToolTipService.SetToolTip(CollapseSidebarButton, english ? "Collapse / expand sidebar" : "Свернуть / развернуть панель");

        AutomationProperties.SetName(MaximizeWindowButton, english ? "Maximize or restore window" : "Развернуть или восстановить окно");
        ToolTipService.SetToolTip(MaximizeWindowButton, english ? "Maximize / restore" : "Развернуть / восстановить");
        AutomationProperties.SetName(MinimizeWindowButton, english ? "Minimize window" : "Свернуть окно");
        ToolTipService.SetToolTip(MinimizeWindowButton, english ? "Minimize" : "Свернуть");
        AutomationProperties.SetName(CloseWindowButton, english ? "Close window" : "Закрыть окно");
        ToolTipService.SetToolTip(CloseWindowButton, english ? "Close" : "Закрыть");

        if (ContentFrame.Content is DependencyObject content) Localization.Apply(content);
        UpdateNavigationSelection();
    }

    internal void ApplyAccent(string accent)
    {
        _accentPreference = accent;
        var isLight = ShellRoot.RequestedTheme == ElementTheme.Light ||
            (_followSystemTheme && ShellRoot.ActualTheme == ElementTheme.Light);
        SetBrushColor("HavenAccentBrush", GetAccentColor(accent, isLight));
        UpdateNavigationSelection();
    }

    private void ApplyPalette(bool light)
    {
        SetBrushColor("HavenPageBackgroundBrush", light
            ? ColorHelper.FromArgb(255, 243, 245, 249)
            : ColorHelper.FromArgb(255, 13, 15, 20));
        SetBrushColor("HavenCardBackgroundBrush", light
            ? ColorHelper.FromArgb(255, 255, 255, 255)
            : ColorHelper.FromArgb(255, 23, 26, 34));
        SetBrushColor("HavenCardBorderBrush", light
            ? ColorHelper.FromArgb(255, 221, 226, 234)
            : ColorHelper.FromArgb(255, 39, 43, 54));
        SetBrushColor("HavenMutedTextBrush", light
            ? ColorHelper.FromArgb(255, 101, 112, 131)
            : ColorHelper.FromArgb(255, 163, 168, 181));
        SetBrushColor("HavenShellBackgroundBrush", light
            ? ColorHelper.FromArgb(255, 233, 237, 244)
            : ColorHelper.FromArgb(255, 16, 18, 24));
        SetBrushColor("HavenAccentBrush", GetAccentColor(_accentPreference, light));
    }

    private static WinUIColor GetAccentColor(string accent, bool light) => (accent, light) switch
    {
        ("Violet", true) => ColorHelper.FromArgb(255, 105, 75, 190),
        ("Cyan", true) => ColorHelper.FromArgb(255, 0, 111, 151),
        ("Gold", true) => ColorHelper.FromArgb(255, 139, 94, 0),
        (_, true) => ColorHelper.FromArgb(255, 168, 58, 67),
        ("Violet", false) => ColorHelper.FromArgb(255, 155, 140, 255),
        ("Cyan", false) => ColorHelper.FromArgb(255, 56, 189, 248),
        ("Gold", false) => ColorHelper.FromArgb(255, 242, 193, 78),
        _ => ColorHelper.FromArgb(255, 226, 81, 91)
    };

    private static void SetBrushColor(string key, WinUIColor color)
    {
        if (Application.Current.Resources.TryGetValue(key, out var value) && value is SolidColorBrush brush)
            brush.Color = color;
    }

    private void SetNavigationSelection(string tag)
    {
        _selectedNavigation = tag;
        UpdateNavigationSelection();
    }

    private void UpdateNavigationSelection()
    {
        var accent = ColorHelper.FromArgb(255, 226, 81, 91);
        if (Application.Current.Resources.TryGetValue("HavenAccentBrush", out var accentResource) &&
            accentResource is SolidColorBrush accentBrush)
            accent = accentBrush.Color;

        var transparent = ColorHelper.FromArgb(0, 0, 0, 0);
        foreach (var item in new (Button Button, string Tag)[]
        {
            (OverviewButton, "overview"),
            (ServerButton, "server"),
            (PerformanceButton, "performance"),
            (FilesButton, "files"),
            (MembersButton, "members"),
            (SettingsButton, "settings")
        })
        {
            var selected = string.Equals(_selectedNavigation, item.Tag, StringComparison.Ordinal);
            item.Button.Background = new SolidColorBrush(selected
                ? ColorHelper.FromArgb(34, accent.R, accent.G, accent.B)
                : transparent);
            item.Button.BorderBrush = new SolidColorBrush(selected ? accent : transparent);
            item.Button.BorderThickness = selected ? new Thickness(1) : new Thickness(0);
        }
    }

    private void NavigationButton_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button button || button.Tag is not string tag) return;
        SetNavigationSelection(tag);
        NavigateToTag(tag);
    }

    private void SettingsButton_Click(object sender, RoutedEventArgs e)
    {
        SetNavigationSelection("settings");
        ContentFrame.Navigate(typeof(Pages.SettingsPage));
    }

    private void CollapseSidebar_Click(object sender, RoutedEventArgs e)
    {
        var compact = !_compactSidebar;
        ApplyCompactSidebar(compact);
        var preferences = AppPreferences.Load();
        preferences.CompactSidebar = compact;
        AppPreferences.Save(preferences);
    }

    private void NavigateToTag(string tag)
    {
        if (tag == "overview") ContentFrame.Navigate(typeof(Pages.OverviewPage));
        else if (tag == "server") ContentFrame.Navigate(typeof(Pages.ServerPage));
        else if (tag == "performance") ContentFrame.Navigate(typeof(Pages.PerformancePage));
        else if (tag == "files") ContentFrame.Navigate(typeof(Pages.FilesPage));
        else if (tag == "members") ContentFrame.Navigate(typeof(Pages.DiscordPage));
        else ContentFrame.Content = new Pages.NativeSectionPage("Haven", "Раздел готовится.");
    }

    private void TitleBar_PointerPressed(object sender, PointerRoutedEventArgs e)
    {
        if (sender is not UIElement dragArea || !e.GetCurrentPoint(dragArea).Properties.IsLeftButtonPressed) return;
        e.Handled = true;
        var hwnd = WindowNative.GetWindowHandle(this);
        ReleaseCapture();
        SendMessage(hwnd, WmNcLButtonDown, new IntPtr(HtCaption), IntPtr.Zero);
    }

    private void TitleBar_DoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        ToggleWindowState();
        e.Handled = true;
    }

    private void MinimizeWindow_Click(object sender, RoutedEventArgs e)
    {
        if (AppWindow.Presenter is OverlappedPresenter presenter) presenter.Minimize();
    }

    private void MaximizeWindow_Click(object sender, RoutedEventArgs e) => ToggleWindowState();

    private void ToggleWindowState()
    {
        if (AppWindow.Presenter is not OverlappedPresenter presenter) return;
        if (presenter.State == OverlappedPresenterState.Maximized) presenter.Restore();
        else presenter.Maximize();
    }

    private void CloseWindow_Click(object sender, RoutedEventArgs e) => Close();

    [DllImport("user32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool ReleaseCapture();

    [DllImport("user32.dll", SetLastError = true)]
    private static extern IntPtr SendMessage(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
}
