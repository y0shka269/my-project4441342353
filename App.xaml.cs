using Haven.Client.Services;
using Microsoft.UI.Xaml;

namespace Haven.Client;

public partial class App : Application
{
    private Window? _window;
    internal MainWindow? MainWindow => _window as MainWindow;

    public App()
    {
        ClientDiagnostics.Write("App constructor entered.");
        ClientDiagnostics.WriteRuntimeContext();
        try
        {
            InitializeComponent();
        }
        catch (Exception ex)
        {
            ClientDiagnostics.Write("App.InitializeComponent failed.", ex);
            ClientDiagnostics.ShowStartupFailure(ex);
            throw;
        }

        ClientDiagnostics.Write("App.InitializeComponent completed.");
        UnhandledException += (_, args) =>
            ClientDiagnostics.Write("Unhandled WinUI exception.", args.Exception);
        AppDomain.CurrentDomain.UnhandledException += (_, args) =>
            ClientDiagnostics.Write("Unhandled process exception.", args.ExceptionObject as Exception);
        ClientDiagnostics.Write("Application object created.");
    }

    protected override async void OnLaunched(LaunchActivatedEventArgs args)
    {
        ClientDiagnostics.Write("Launch requested.");
        try
        {
            _window = new MainWindow();
            _window.Activate();
            ClientDiagnostics.Write("Main window activated.");

            var hostReady = await HostProcessBootstrap.EnsureRunningAsync();
            ClientDiagnostics.Write(hostReady
                ? "Haven Host is ready."
                : "Haven Host did not become ready; the client window remains available.");
        }
        catch (Exception ex)
        {
            ClientDiagnostics.Write("Startup failed.", ex);
            ClientDiagnostics.ShowStartupFailure(ex);
        }
    }
}
