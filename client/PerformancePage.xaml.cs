using Haven.Client.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Dispatching;

namespace Haven.Client.Pages;

public sealed partial class PerformancePage : Page
{
    private readonly HostApiClient _host = new();
    private readonly DispatcherTimer _poll = new() { Interval = TimeSpan.FromSeconds(15) };
    private bool _busy;

    public PerformancePage()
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
            var server = await _host.GetServerStatusAsync();
            var spark = await _host.GetSparkStatusAsync();
            SparkInfo.Text = spark.BuiltIn
                ? $"Spark уже встроен в {spark.Core} {spark.MinecraftVersion}."
                : spark.Installed
                    ? $"Spark установлен ({spark.File ?? spark.TargetDir})."
                    : spark.Supported
                        ? $"Spark поддерживается для {spark.Core} {spark.MinecraftVersion}, но ещё не установлен."
                        : "Для текущей сборки статус Spark недоступен.";
            InstallButton.Visibility = spark.Supported && !spark.BuiltIn && !spark.Installed
                ? Visibility.Visible : Visibility.Collapsed;
            InstallButton.IsEnabled = !server.Running;
            if (server.Running && InstallButton.Visibility == Visibility.Visible)
                TpsInfo.Text = "Для установки Spark сначала останови сервер.";

            var tps = await _host.GetTpsAsync();
            if (tps.Available)
            {
                Tps1.Text = Format(tps.Tps1m);
                Tps5.Text = Format(tps.Tps5m);
                Tps15.Text = Format(tps.Tps15m);
                TpsInfo.Text = tps.Message ?? "Метрики успешно получены от Spark.";
            }
            else
            {
                Tps1.Text = Tps5.Text = Tps15.Text = "—";
                TpsInfo.Text = tps.Message ?? "Spark пока не вернул данные. Убедись, что сервер запущен и Spark доступен.";
            }
        }
        catch (Exception ex)
        {
            Tps1.Text = Tps5.Text = Tps15.Text = "—";
            TpsInfo.Text = "Не удалось получить данные: " + ex.Message;
            SparkInfo.Text = "Проверь, что Haven Host запущен и доступен.";
        }
        finally { _busy = false; Localization.Apply(this); }
    }

    private static string Format(double? value) => value is null ? "—" : value.Value.ToString("0.0");
    private async void Poll_Tick(object? sender, object e) => await RefreshAsync();
    private async void Refresh_Click(object sender, RoutedEventArgs e) => await RefreshAsync();

    private async void Query_Click(object sender, RoutedEventArgs e)
    {
        QueryButton.IsEnabled = false;
        try
        {
            await _host.RequestTpsAsync();
            TpsInfo.Text = "Запрос отправлен Spark…";
            await Task.Delay(900);
            await RefreshAsync();
        }
        catch (Exception ex) { TpsInfo.Text = ex.Message; }
        finally { QueryButton.IsEnabled = true; Localization.Apply(this); }
    }

    private async void Install_Click(object sender, RoutedEventArgs e)
    {
        InstallButton.IsEnabled = false;
        try
        {
            TpsInfo.Text = await _host.InstallSparkAsync();
            await RefreshAsync();
        }
        catch (Exception ex) { TpsInfo.Text = ex.Message; }
        finally { InstallButton.IsEnabled = true; Localization.Apply(this); }
    }
}
