using System.Diagnostics;
using System.Net;
using System.Net.Http.Json;

namespace Haven.Client.Services;

internal static class HostProcessBootstrap
{
    private static readonly Uri HelloEndpoint = new("http://127.0.0.1:4174/api/host/hello");

    public static async Task<bool> EnsureRunningAsync(CancellationToken cancellationToken = default)
    {
        using var client = new HttpClient { Timeout = TimeSpan.FromSeconds(1) };
        if (await IsReadyAsync(client, cancellationToken)) return true;

        var hostPath = Path.Combine(AppContext.BaseDirectory, "haven-host.exe");
        if (!File.Exists(hostPath))
        {
            ClientDiagnostics.Write($"Haven Host executable is missing: {hostPath}");
            return false;
        }

        try
        {
            var start = new ProcessStartInfo
            {
                FileName = hostPath,
                WorkingDirectory = AppContext.BaseDirectory,
                UseShellExecute = false,
                CreateNoWindow = true,
                WindowStyle = ProcessWindowStyle.Hidden
            };
            var process = Process.Start(start);
            ClientDiagnostics.Write(process is null
                ? $"Windows did not start Haven Host: {hostPath}"
                : $"Started Haven Host (pid {process.Id}) from {hostPath}.");
        }
        catch (Exception ex)
        {
            ClientDiagnostics.Write($"Could not start Haven Host from {hostPath}.", ex);
            // Keep the client usable; connection state is shown in the UI.
        }

        var deadline = DateTime.UtcNow.AddSeconds(12);
        while (DateTime.UtcNow < deadline && !cancellationToken.IsCancellationRequested)
        {
            await Task.Delay(300, cancellationToken);
            if (await IsReadyAsync(client, cancellationToken)) return true;
        }
        return false;
    }

    private static async Task<bool> IsReadyAsync(HttpClient client, CancellationToken cancellationToken)
    {
        try
        {
            using var response = await client.GetAsync(HelloEndpoint, cancellationToken);
            if (!response.IsSuccessStatusCode) return false;
            var hello = await response.Content.ReadFromJsonAsync<HostHello>(cancellationToken: cancellationToken);
            return hello is { ProtocolMajor: 1 };
        }
        catch (HttpRequestException) { return false; }
        catch (TaskCanceledException) when (!cancellationToken.IsCancellationRequested) { return false; }
    }
}
