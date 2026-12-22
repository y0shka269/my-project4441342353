using Haven.Client.Services;
using Microsoft.UI.Xaml;
using Windows.ApplicationModel.DataTransfer;
using System.Diagnostics;
using Microsoft.UI.Xaml.Controls;

namespace Haven.Client.Pages;

public sealed partial class SettingsPage : Page
{
    private readonly HostApiClient _host = new();
    private AppPreferences _preferences = new();
    private bool _initialized;
    private bool _updatingAppearance;
    private bool _loadingLaunch = true;
    private bool _launchDirty;

    public SettingsPage()
    {
        InitializeComponent();
        Loaded += async (_, _) => { Localization.Apply(this); await LoadAsync(); };
    }

    private void SetStatus(string russian, string english) =>
        FolderStatus.Text = AppPreferences.Load().Language == "en-US" ? english : russian;

    private async Task LoadAsync()
    {
        _preferences = AppPreferences.Load();
        ThemeModeComboBox.SelectedIndex = _preferences.Theme switch
        {
            "Dark" => 1,
            "Light" => 2,
            _ => 0
        };
        LanguageComboBox.SelectedIndex = _preferences.Language == "en-US" ? 1 : 0;
        AccentComboBox.SelectedIndex = _preferences.Accent switch
        {
            "Violet" => 1,
            "Cyan" => 2,
            "Gold" => 3,
            _ => 0
        };
        CompactSidebarToggle.IsOn = _preferences.CompactSidebar;
        StartPageComboBox.SelectedIndex = _preferences.StartPage switch
        {
            "server" => 1,
            "performance" => 2,
            "files" => 3,
            "members" => 4,
            _ => 0
        };
        _initialized = true;
        try
        {
            var settings = await _host.GetClientSettingsAsync();
            SetServerFolderPath(settings.ServerRoot);
            var launch = await _host.GetLaunchConfigurationAsync();
            JavaPathBox.Text = launch.JavaPath;
            XmsBox.Value = launch.XmsMb;
            XmxBox.Value = launch.XmxMb;
        }
        catch (Exception ex)
        {
            SetStatus("Не удалось получить настройки Host: " + ex.Message, "Could not load Host settings: " + ex.Message);
        }
        finally
        {
            _loadingLaunch = false;
            SetLaunchDirty(false);
            UpdateLaunchPreview();
        }
    }

    private void ThemeMode_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || _updatingAppearance || ThemeModeComboBox.SelectedItem is not ComboBoxItem item) return;
        _preferences.Theme = item.Tag?.ToString() ?? "System";
        AppPreferences.Save(_preferences);
        if (App.Current is App app)
        {
            app.MainWindow?.ApplyTheme(_preferences.Theme);
            app.MainWindow?.ApplyAccent(_preferences.Accent);
        }
        SetStatus("Тема сохранена.", "Theme saved.");
    }

    private void Accent_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || _updatingAppearance || AccentComboBox.SelectedItem is not ComboBoxItem item) return;
        _preferences.Accent = item.Tag?.ToString() ?? "Coral";
        AppPreferences.Save(_preferences);
        if (App.Current is App app) app.MainWindow?.ApplyAccent(_preferences.Accent);
        SetStatus("Акцентный цвет сохранён.", "Accent color saved.");
    }

    private void ResetAppearance_Click(object sender, RoutedEventArgs e)
    {
        _updatingAppearance = true;
        try
        {
            _preferences.Theme = "System";
            _preferences.Accent = "Coral";
            AppPreferences.Save(_preferences);
            ThemeModeComboBox.SelectedIndex = 0;
            AccentComboBox.SelectedIndex = 0;
            if (App.Current is App app)
            {
                app.MainWindow?.ApplyTheme(_preferences.Theme);
                app.MainWindow?.ApplyAccent(_preferences.Accent);
            }
        }
        finally { _updatingAppearance = false; }
        SetStatus("Оформление сброшено к системной теме и коралловому акценту.", "Appearance reset to system theme and coral accent.");
    }

    private void CompactSidebar_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        _preferences.CompactSidebar = CompactSidebarToggle.IsOn;
        AppPreferences.Save(_preferences);
        if (App.Current is App app) app.MainWindow?.ApplyCompactSidebar(_preferences.CompactSidebar);
        SetStatus("Настройка боковой панели сохранена.", "Sidebar preference saved.");
    }

    private void StartPage_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || StartPageComboBox.SelectedItem is not ComboBoxItem item) return;
        _preferences.StartPage = item.Tag?.ToString() ?? "overview";
        AppPreferences.Save(_preferences);
        SetStatus("Стартовый экран будет открыт при следующем запуске Haven.", "The selected start page will open the next time Haven starts.");
    }

    private void ResetWindowSize_Click(object sender, RoutedEventArgs e)
    {
        if (App.Current is App app) app.MainWindow?.ResetWindowSize();
        SetStatus("Размер окна сброшен к 1280 × 820.", "Window size reset to 1280 × 820.");
    }

    private void Language_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || LanguageComboBox.SelectedItem is not ComboBoxItem item) return;
        _preferences.Language = item.Tag?.ToString() ?? "ru-RU";
        AppPreferences.Save(_preferences);
        if (App.Current is App app) app.MainWindow?.ApplyLanguage();
        FolderStatus.Text = _preferences.Language == "en-US"
            ? "Language preference saved. Some live status messages may remain in Russian."
            : "Выбор языка сохранён. Некоторые динамические сообщения могут оставаться на английском.";
    }

    private async void ChooseJava_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            var result = await _host.PickJavaExecutableAsync();
            if (!result.Cancelled && !string.IsNullOrWhiteSpace(result.Path))
                JavaPathBox.Text = result.Path;
        }
        catch (Exception ex) { SetStatus(ex.Message, ex.Message); }
    }

    private void LaunchInput_Changed(object sender, TextChangedEventArgs e) => MarkLaunchDirty();

    private void LaunchInput_ValueChanged(NumberBox sender, NumberBoxValueChangedEventArgs e) => MarkLaunchDirty();

    private void MarkLaunchDirty()
    {
        if (_loadingLaunch) return;
        SetLaunchDirty(true);
        UpdateLaunchPreview();
    }

    private void SetLaunchDirty(bool dirty)
    {
        _launchDirty = dirty;
        SaveLaunchButton.IsEnabled = dirty;
        LaunchDirtyHint.Text = dirty
            ? (AppPreferences.Load().Language == "en-US" ? "Unsaved launch settings" : "Параметры запуска не сохранены")
            : string.Empty;
    }

    private void UpdateLaunchPreview()
    {
        var xms = double.IsFinite(XmsBox.Value) ? XmsBox.Value.ToString("0", System.Globalization.CultureInfo.InvariantCulture) : "—";
        var xmx = double.IsFinite(XmxBox.Value) ? XmxBox.Value.ToString("0", System.Globalization.CultureInfo.InvariantCulture) : "—";
        LaunchPreview.Text = $"-Xms{xms}M  -Xmx{xmx}M";
    }

    private void MemoryPreset_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button button || !int.TryParse(button.Tag?.ToString(), out var xmx)) return;
        XmsBox.Value = xmx / 2;
        XmxBox.Value = xmx;
        MarkLaunchDirty();
    }

    private void UsePath_Click(object sender, RoutedEventArgs e)
    {
        JavaPathBox.Text = string.Empty;
        MarkLaunchDirty();
    }

    private async void SaveLaunch_Click(object sender, RoutedEventArgs e)
    {
        if (!_launchDirty) return;
        if (!double.IsFinite(XmsBox.Value) || !double.IsFinite(XmxBox.Value))
        {
            SetStatus("Укажи числовые значения Xms и Xmx.", "Enter numeric Xms and Xmx values.");
            return;
        }
        if (XmsBox.Value != Math.Truncate(XmsBox.Value) || XmxBox.Value != Math.Truncate(XmxBox.Value))
        {
            SetStatus("Значения Xms и Xmx должны быть целыми числами.", "Xms and Xmx must be whole numbers.");
            return;
        }
        var xms = (int)XmsBox.Value;
        var xmx = (int)XmxBox.Value;
        if (xms < 128 || xmx < 128 || xms > 262144 || xmx > 262144 || xms > xmx)
        {
            SetStatus("Память должна быть 128–262144 МБ; Xms не может превышать Xmx.", "Memory must be 128–262144 MB; Xms cannot exceed Xmx.");
            return;
        }

        var javaPath = JavaPathBox.Text.Trim();
        if (!string.IsNullOrEmpty(javaPath) && !File.Exists(javaPath))
        {
            SetStatus("Указанный файл Java не найден. Выбери java.exe или очисти путь, чтобы использовать PATH.", "The Java executable was not found. Choose java.exe or clear the path to use PATH.");
            return;
        }

        SaveLaunchButton.IsEnabled = false;
        try
        {
            await _host.SaveLaunchConfigurationAsync(new LaunchConfiguration(javaPath, xms, xmx));
            SetStatus("Параметры Java и памяти сохранены. Они применятся при следующем запуске.", "Java and memory settings saved. They will apply on the next server start.");
            SetLaunchDirty(false);
        }
        catch (Exception ex) { SetStatus(ex.Message, ex.Message); }
        finally { SaveLaunchButton.IsEnabled = _launchDirty; }
    }

    private void SetServerFolderPath(string? path)
    {
        ServerFolderBox.Text = path ?? string.Empty;
        var hasPath = !string.IsNullOrWhiteSpace(path);
        OpenServerFolderButton.IsEnabled = hasPath;
        CopyServerFolderButton.IsEnabled = hasPath;
    }

    private void OpenServerFolder_Click(object sender, RoutedEventArgs e)
    {
        if (string.IsNullOrWhiteSpace(ServerFolderBox.Text)) return;
        try
        {
            Process.Start(new ProcessStartInfo(ServerFolderBox.Text) { UseShellExecute = true });
        }
        catch (Exception ex) { SetStatus("Не удалось открыть папку: " + ex.Message, "Could not open folder: " + ex.Message); }
    }

    private async void CopyServerFolder_Click(object sender, RoutedEventArgs e)
    {
        if (string.IsNullOrWhiteSpace(ServerFolderBox.Text)) return;
        try
        {
            var data = new DataPackage();
            data.SetText(ServerFolderBox.Text);
            Clipboard.SetContent(data);
            SetStatus("Путь скопирован в буфер обмена.", "Folder path copied to clipboard.");
        }
        catch (Exception ex) { SetStatus("Не удалось скопировать путь: " + ex.Message, "Could not copy path: " + ex.Message); }
    }

    private async void ChooseServerFolder_Click(object sender, RoutedEventArgs e)
    {
        var button = (Button)sender;
        button.IsEnabled = false;
        SetStatus("Открыл системный выбор папки…", "Opened the system folder picker…");
        try
        {
            var result = await _host.PickServerFolderAsync();
            if (!result.Cancelled && !string.IsNullOrWhiteSpace(result.ServerRoot))
            {
                SetServerFolderPath(result.ServerRoot);
                SetStatus("Рабочая папка сервера сохранена.", "Server working folder saved.");
            }
        }
        catch (Exception ex)
        {
            SetStatus(ex.Message, ex.Message);
        }
        finally { button.IsEnabled = true; }
    }
}
