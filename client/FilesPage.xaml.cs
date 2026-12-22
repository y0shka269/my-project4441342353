using Haven.Client.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Haven.Client.Pages;

public sealed partial class FilesPage : Page
{
    private readonly HostApiClient _host = new();
    private string _directory = "";
    private string? _selectedPath;
    private bool _loading;
    private bool _editable;

    public FilesPage()
    {
        InitializeComponent();
        Loaded += async (_, _) => { Localization.Apply(this); await BrowseAsync(""); };
    }

    private async Task BrowseAsync(string path)
    {
        _loading = true;
        try
        {
            var listing = await _host.GetFilesAsync(path);
            _directory = listing.Path ?? "";
            CurrentPath.Text = string.IsNullOrEmpty(_directory) ? "/" : "/" + _directory.Replace('\\', '/');
            Entries.ItemsSource = listing.Entries;
            SelectedName.Text = "Выбери файл";
            EditorHint.Text = "Текстовые файлы можно редактировать.";
            Editor.Text = "";
            Editor.Visibility = Visibility.Collapsed;
            PreviewMessage.Visibility = Visibility.Visible;
            PreviewMessage.Text = listing.Entries.Count == 0 ? "Эта папка пуста." : "Выбери файл слева для просмотра.";
            OpenExternalButton.Visibility = Visibility.Collapsed;
            SaveButton.IsEnabled = false;
            _selectedPath = null;
            _editable = false;
            Status.Text = $"Элементов: {listing.Entries.Count}";
        }
        catch (Exception ex)
        {
            Status.Text = ex.Message;
            PreviewMessage.Text = "Не удалось загрузить папку. Проверь подключение, вход и выбранный каталог сервера.";
            PreviewMessage.Visibility = Visibility.Visible;
            Editor.Visibility = Visibility.Collapsed;
            Entries.ItemsSource = null;
        }
        finally { _loading = false; Localization.Apply(this); }
    }

    private async Task OpenEntryAsync(FileEntry entry)
    {
        var relative = string.IsNullOrEmpty(_directory) ? entry.Name : $"{_directory}/{entry.Name}";
        if (entry.IsDirectory)
        {
            await BrowseAsync(relative);
            return;
        }

        _selectedPath = relative;
        SelectedName.Text = entry.Name;
        SaveButton.IsEnabled = false;
        OpenExternalButton.Visibility = Visibility.Collapsed;
        try
        {
            var file = await _host.ReadFileAsync(relative);
            if (file.Kind == "text")
            {
                _editable = true;
                Editor.Text = file.Content ?? "";
                Editor.Visibility = Visibility.Visible;
                PreviewMessage.Visibility = Visibility.Collapsed;
                EditorHint.Text = "Текстовый файл · перед сохранением Host создаст резервную копию.";
                SaveButton.IsEnabled = true;
                Status.Text = "Файл открыт";
            }
            else
            {
                _editable = false;
                Editor.Visibility = Visibility.Collapsed;
                PreviewMessage.Visibility = Visibility.Visible;
                PreviewMessage.Text = file.Kind == "binary"
                    ? file.Preview ?? "Это бинарный файл; редактирование отключено."
                    : $"Формат {file.Mime ?? file.Kind} пока не встроен в нативный просмотрщик.";
                EditorHint.Text = file.Kind == "binary" ? "Бинарный файл · только безопасное открытие" : "Предпросмотр через системное приложение";
                OpenExternalButton.Visibility = Visibility.Visible;
                Status.Text = "Встроенное редактирование недоступно для этого формата.";
            }
        }
        catch (Exception ex)
        {
            _editable = false;
            Editor.Visibility = Visibility.Collapsed;
            PreviewMessage.Visibility = Visibility.Visible;
            PreviewMessage.Text = "Не удалось прочитать файл. Можно попробовать открыть его приложением Windows.";
            EditorHint.Text = "Чтение не удалось";
            OpenExternalButton.Visibility = Visibility.Visible;
            Status.Text = ex.Message;
        }
        Localization.Apply(this);
    }

    private async void Entries_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_loading || Entries.SelectedItem is not FileEntry entry) return;
        await OpenEntryAsync(entry);
    }

    private async void Parent_Click(object sender, RoutedEventArgs e)
    {
        if (string.IsNullOrEmpty(_directory)) return;
        var parent = _directory.Replace('\\', '/').Split('/', StringSplitOptions.RemoveEmptyEntries);
        await BrowseAsync(parent.Length <= 1 ? "" : string.Join('/', parent[..^1]));
    }

    private async void Refresh_Click(object sender, RoutedEventArgs e) => await BrowseAsync(_directory);

    private async void Save_Click(object sender, RoutedEventArgs e)
    {
        if (!_editable || string.IsNullOrEmpty(_selectedPath)) return;
        SaveButton.IsEnabled = false;
        try
        {
            await _host.WriteFileAsync(_selectedPath, Editor.Text);
            Status.Text = "Сохранено. Резервная копия создана Host.";
        }
        catch (Exception ex) { Status.Text = "Не удалось сохранить: " + ex.Message; }
        finally { SaveButton.IsEnabled = true; Localization.Apply(this); }
    }

    private async void OpenExternal_Click(object sender, RoutedEventArgs e)
    {
        if (string.IsNullOrEmpty(_selectedPath)) return;
        OpenExternalButton.IsEnabled = false;
        try
        {
            await _host.OpenFileAsync(_selectedPath);
            Status.Text = "Файл передан приложению Windows по умолчанию.";
        }
        catch (Exception ex) { Status.Text = ex.Message; }
        finally { OpenExternalButton.IsEnabled = true; Localization.Apply(this); }
    }
}
