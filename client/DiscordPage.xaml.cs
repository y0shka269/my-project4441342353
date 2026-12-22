using Haven.Client.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Dispatching;
using System.Diagnostics;

namespace Haven.Client.Pages;

public sealed partial class DiscordPage : Page
{
    private readonly HostApiClient _host = new();
    private readonly DispatcherTimer _poll = new() { Interval = TimeSpan.FromSeconds(3) };
    private bool _busy;

    public DiscordPage()
    {
        InitializeComponent();
        Loaded += async (_, _) =>
        {
            Localization.Apply(this);
            _poll.Tick += Poll_Tick;
            _poll.Start();
            await RefreshAsync();
        };
        Unloaded += (_, _) => _poll.Stop();
    }

    private async Task RefreshAsync()
    {
        if (_busy) return;
        _busy = true;
        try
        {
            var state = await _host.GetDiscordStatusAsync();
            var hasIdentity = state.IdentityVerified || state.Authorized;
            ProfileName.Text = hasIdentity ? state.Name ?? "Discord-профиль" : "Нет подтверждённого профиля";
            ConnectionLabel.Text = state.Authorized
                ? "Доступ Haven активен"
                : hasIdentity ? "Discord и роль подтверждены · требуется второй фактор" : "Discord не подключён";
            ProfileMessage.Text = state.Message ?? (hasIdentity
                ? "Для доступа нужны пароль профиля и индивидуальное разрешение владельца."
                : "Войди через Discord, чтобы проверить профиль и членство.");
            LoginButton.Visibility = hasIdentity ? Visibility.Collapsed : Visibility.Visible;
            LogoutButton.Visibility = hasIdentity ? Visibility.Visible : Visibility.Collapsed;
            Status.Text = state.Authorized
                ? "Проверка доступа завершена."
                : hasIdentity
                    ? "Пока не вводи пароль: безопасная серверная система паролей и персональных разрешений ещё не подключена. Управляющие API закрыты."
                    : "После подтверждения в браузере вернись сюда — статус обновится автоматически.";
        }
        catch (Exception ex)
        {
            ConnectionLabel.Text = "Host недоступен";
            ProfileMessage.Text = "Не удалось получить статус Discord. Проверь, что Haven Host запущен.";
            Status.Text = ex.Message;
        }
        finally { _busy = false; Localization.Apply(this); }
    }

    private async void Poll_Tick(object? sender, object e) => await RefreshAsync();
    private async void Refresh_Click(object sender, RoutedEventArgs e) => await RefreshAsync();

    private async void Login_Click(object sender, RoutedEventArgs e)
    {
        LoginButton.IsEnabled = false;
        try
        {
            var login = await _host.StartDiscordLoginAsync();
            Process.Start(new ProcessStartInfo(login.Url) { UseShellExecute = true });
            Status.Text = "Открыл страницу авторизации Discord в системном браузере. Вернись в Haven после подтверждения.";
            await RefreshAsync();
        }
        catch (Exception ex) { Status.Text = "Не удалось начать вход: " + ex.Message; }
        finally { LoginButton.IsEnabled = true; Localization.Apply(this); }
    }

    private async void Logout_Click(object sender, RoutedEventArgs e)
    {
        LogoutButton.IsEnabled = false;
        try
        {
            await _host.LogoutDiscordAsync();
            Status.Text = "Сессия Discord удалена.";
            await RefreshAsync();
        }
        catch (Exception ex) { Status.Text = "Не удалось выйти: " + ex.Message; }
        finally { LogoutButton.IsEnabled = true; Localization.Apply(this); }
    }
}
