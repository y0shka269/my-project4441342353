using Haven.Client.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Dispatching;

namespace Haven.Client.Pages;

public sealed partial class OverviewPage : Page
{
    private readonly HostApiClient _host = new();
    private readonly DispatcherTimer _poll = new() { Interval = TimeSpan.FromSeconds(15) };
    private bool _busy;

    public OverviewPage()
    {
        InitializeComponent();
        Loaded += async (_, _) => { Localization.Apply(this); _poll.Tick += Poll_Tick; _poll.Start(); await RefreshAsync(); };
        Unloaded += (_, _) => _poll.Stop();
    }

    private async Task RefreshAsync()
    {
        if (_busy) return;
        _busy = true;
        try
        {
            var hello = await _host.GetHelloAsync();
            HostState.Text = $"Host подключён · протокол {hello.Protocol} · PID {hello.HostPid} · удалённое подключение пока выключено";
            HostServerStatus server;
            try { server = await _host.GetServerStatusAsync(); }
            catch (Exception ex)
            {
                ServerState.Text = "Для статуса сервера и управления требуется вход/разрешение: " + ex.Message;
                SparkState.Text = "Подключение к Host есть; авторизуйся через Discord, чтобы получить метрики.";
                TpsState.Text = "TPS: —";
                return;
            }
            StartServerButton.IsEnabled = !server.Running;
            StopServerButton.IsEnabled = server.Running;
            ServerState.Text = server.Running
                ? $"Сервер работает · {server.Server.Core} {server.Server.MinecraftVersion} · игроки: {server.Server.PlayersOnline?.ToString() ?? "нет надёжных данных"}/{server.Server.MaxPlayers?.ToString() ?? "—"}"
                : "Сервер остановлен";
            var spark = await _host.GetSparkStatusAsync();
            SparkState.Text = spark.BuiltIn
                ? $"Spark уже встроен в {spark.Core} {spark.MinecraftVersion}. Устанавливать файл не нужно."
                : spark.Installed
                    ? $"Spark найден: {spark.File ?? spark.TargetDir}. TPS можно запросить у работающего сервера."
                    : $"Сборка для {spark.Core} {spark.MinecraftVersion}: {spark.Platform}; Haven установит её в {spark.TargetDir}. Сервер нужно остановить.";
            InstallSparkButton.IsEnabled = !server.Running && !spark.Installed;
            InstallSparkButton.Visibility = spark.BuiltIn || spark.Installed ? Visibility.Collapsed : Visibility.Visible;
            if (server.Running && spark.Installed) await _host.RequestTpsAsync();
            var tps = await _host.GetTpsAsync();
            TpsState.Text = tps.Available && tps.Tps1m is not null
                ? $"TPS · 1 мин {tps.Tps1m:0.0} | 5 мин {tps.Tps5m:0.0} | 15 мин {tps.Tps15m:0.0}"
                : tps.Message ?? "TPS: ожидаю ответ Spark";
            StatusMessage.Text = "TPS опрашивается раз в 15 секунд, когда Host авторизован, сервер запущен и Spark доступен.";
        }
        catch (Exception ex)
        {
            HostState.Text = "Haven Host не отвечает на 127.0.0.1:4174. Проверь запуск Host и журнал в %LOCALAPPDATA%\\Haven\\logs.";
            SparkState.Text = "Для Spark сначала подключи Host.";
            TpsState.Text = "TPS: —";
            StatusMessage.Text = ex.Message;
        }
        finally { _busy = false; Localization.Apply(this); }
    }

    private async void Poll_Tick(object? sender, object e) => await RefreshAsync();

    private async void Refresh_Click(object sender, RoutedEventArgs e) => await RefreshAsync();

    private async void InstallSpark_Click(object sender, RoutedEventArgs e)
    {
        InstallSparkButton.IsEnabled = false;
        try
        {
            var result = await _host.InstallSparkAsync();
            StatusMessage.Text = result;
            await RefreshAsync();
        }
        catch (Exception ex) { StatusMessage.Text = ex.Message; }
        finally { InstallSparkButton.IsEnabled = true; Localization.Apply(this); }
    }

    private async void StartServer_Click(object sender, RoutedEventArgs e)
    {
        StartServerButton.IsEnabled = false;
        try { await _host.StartServerAsync(); StatusMessage.Text = "Команда запуска отправлена."; await RefreshAsync(); }
        catch (Exception ex) { StatusMessage.Text = ex.Message; StartServerButton.IsEnabled = true; Localization.Apply(this); }
    }

    private async void StopServer_Click(object sender, RoutedEventArgs e)
    {
        StopServerButton.IsEnabled = false;
        try { await _host.StopServerAsync(); StatusMessage.Text = "Сервер штатно остановлен."; await RefreshAsync(); }
        catch (Exception ex) { StatusMessage.Text = ex.Message; StopServerButton.IsEnabled = true; Localization.Apply(this); }
    }

    private async void RefreshTps_Click(object sender, RoutedEventArgs e)
    {
        RefreshTpsButton.IsEnabled = false;
        try { await _host.RequestTpsAsync(); await Task.Delay(900); await RefreshAsync(); }
        catch (Exception ex) { StatusMessage.Text = ex.Message; }
        finally { RefreshTpsButton.IsEnabled = true; Localization.Apply(this); }
    }
}
