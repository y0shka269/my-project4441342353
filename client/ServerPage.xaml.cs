using Haven.Client.Services;
using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace Haven.Client.Pages;

public sealed partial class ServerPage : Page
{
    private readonly HostApiClient _host = new();
    private readonly DispatcherTimer _poll = new() { Interval = TimeSpan.FromSeconds(5) };
    private bool _busy;

    public ServerPage()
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
            var status = await _host.GetServerStatusAsync();
            var server = status.Server;
            var logs = status.Logs ?? string.Empty;
            if (logs.Length > 60000) logs = logs[^60000..];
            if (ConsoleOutput.Text != logs) ConsoleOutput.Text = logs;
            ConsoleStatus.Text = status.Running
                ? "Консоль подключена. Команды отправляются в работающий сервер."
                : "Сервер остановлен; консоль станет доступна после запуска.";
            SendCommandButton.IsEnabled = status.Running;
            StateLabel.Text = status.Running ? "СЕРВЕР РАБОТАЕТ" : "СЕРВЕР ОСТАНОВЛЕН";
            StateIndicator.Fill = new SolidColorBrush(status.Running
                ? ColorHelper.FromArgb(255, 91, 205, 143)
                : ColorHelper.FromArgb(255, 137, 144, 158));
            ServerName.Text = string.IsNullOrWhiteSpace(server.Core) ? "Minecraft server" : server.Core;
            ServerSummary.Text = status.Running
                ? "Процесс запущен Haven Host"
                : "Процесс сервера сейчас не запущен";
            CoreValue.Text = string.IsNullOrWhiteSpace(server.Core) ? "—" : server.Core;
            VersionValue.Text = string.IsNullOrWhiteSpace(server.MinecraftVersion) ? "—" : server.MinecraftVersion;
            PlayersValue.Text = server.PlayersOnline is int online
                ? $"{online} / {server.MaxPlayers?.ToString() ?? "—"}"
                : "Нет данных";
            UptimeValue.Text = status.Running ? FormatUptime(status.UptimeSeconds) : "—";
            StartButton.IsEnabled = !status.Running;
            StopButton.IsEnabled = status.Running;
            Message.Text = server.TpsWarning ?? "Статус обновляется автоматически раз в 5 секунд.";
        }
        catch (Exception ex)
        {
            StateLabel.Text = "НЕТ СВЯЗИ С HOST";
            ConsoleStatus.Text = "Не удалось подключить консоль. Проверь Host и права Discord.";
            SendCommandButton.IsEnabled = false;
            StateIndicator.Fill = new SolidColorBrush(ColorHelper.FromArgb(255, 231, 106, 106));
            ServerSummary.Text = "Не удалось получить состояние сервера.";
            CoreValue.Text = VersionValue.Text = PlayersValue.Text = UptimeValue.Text = "—";
            StartButton.IsEnabled = StopButton.IsEnabled = false;
            Message.Text = ex.Message;
        }
        finally { _busy = false; Localization.Apply(this); }
    }

    private static string FormatUptime(ulong seconds)
    {
        var elapsed = TimeSpan.FromSeconds(seconds);
        var english = AppPreferences.Load().Language == "en-US";
        if (elapsed.TotalDays >= 1)
            return english
                ? $"{(int)elapsed.TotalDays}d {elapsed.Hours:00}:{elapsed.Minutes:00}:{elapsed.Seconds:00}"
                : $"{(int)elapsed.TotalDays} д {elapsed.Hours:00}:{elapsed.Minutes:00}:{elapsed.Seconds:00}";
        return $"{(int)elapsed.TotalHours:00}:{elapsed.Minutes:00}:{elapsed.Seconds:00}";
    }

    private async void SendCommand_Click(object sender, RoutedEventArgs e) => await SendCommandAsync();

    private async void CommandInput_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != VirtualKey.Enter) return;
        e.Handled = true;
        await SendCommandAsync();
    }

    private async Task SendCommandAsync()
    {
        var command = CommandInput.Text.Trim();
        if (string.IsNullOrWhiteSpace(command)) return;
        if (command.Contains('\n') || command.Contains('\r') || command.Length > 4096)
        {
            Message.Text = "Команда должна быть одной строкой не длиннее 4096 символов.";
            Localization.Apply(this);
            return;
        }

        SendCommandButton.IsEnabled = false;
        try
        {
            await _host.SendServerCommandAsync(command);
            CommandInput.Text = string.Empty;
            Message.Text = "Команда отправлена серверу.";
            await RefreshAsync();
        }
        catch (Exception ex) { Message.Text = ex.Message; }
        finally
        {
            SendCommandButton.IsEnabled = true;
            Localization.Apply(this);
        }
    }

    private async void Poll_Tick(object? sender, object e) => await RefreshAsync();
    private async void Refresh_Click(object sender, RoutedEventArgs e) => await RefreshAsync();

    private async void Start_Click(object sender, RoutedEventArgs e)
    {
        StartButton.IsEnabled = false;
        try
        {
            await _host.StartServerAsync();
            Message.Text = "Команда запуска отправлена Host.";
            await RefreshAsync();
        }
        catch (Exception ex) { Message.Text = ex.Message; }
        finally { await RefreshAsync(); }
    }

    private async void Stop_Click(object sender, RoutedEventArgs e)
    {
        StopButton.IsEnabled = false;
        try
        {
            await _host.StopServerAsync();
            Message.Text = "Команда штатной остановки отправлена Host.";
            await RefreshAsync();
        }
        catch (Exception ex) { Message.Text = ex.Message; }
        finally { await RefreshAsync(); }
    }
}
