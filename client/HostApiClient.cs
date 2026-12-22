using System.Net.Http.Json;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Haven.Client.Services;

public sealed class HostApiClient
{
    private static readonly HttpClient Http = new() { BaseAddress = new Uri("http://127.0.0.1:4174/"), Timeout = TimeSpan.FromSeconds(8) };
    // The system folder picker can remain open while the user browses; it must not inherit the short API timeout.
    private static readonly HttpClient FolderPickerHttp = new() { BaseAddress = new Uri("http://127.0.0.1:4174/"), Timeout = TimeSpan.FromMinutes(5) };
    private static readonly JsonSerializerOptions Json = new(JsonSerializerDefaults.Web) { PropertyNameCaseInsensitive = true };

    public async Task<HostHello> GetHelloAsync(CancellationToken ct = default) =>
        await ReadAsync<HostHello>("api/host/hello", ct);

    public async Task<HostServerStatus> GetServerStatusAsync(CancellationToken ct = default) =>
        await ReadAsync<HostServerStatus>("api/status", ct);

    public async Task<SparkStatus> GetSparkStatusAsync(CancellationToken ct = default) =>
        await ReadAsync<SparkStatus>("api/monitor/spark", ct);

    public Task<TpsSnapshot> GetTpsAsync(CancellationToken ct = default) =>
        ReadAsync<TpsSnapshot>("api/monitor/tps", ct);

    public Task<DiscordStatus> GetDiscordStatusAsync(CancellationToken ct = default) =>
        ReadAsync<DiscordStatus>("api/discord/status", ct);

    public Task<HostClientSettings> GetClientSettingsAsync(CancellationToken ct = default) =>
        ReadAsync<HostClientSettings>("api/app/settings", ct);

    public Task<LaunchConfiguration> GetLaunchConfigurationAsync(CancellationToken ct = default) =>
        ReadAsync<LaunchConfiguration>("api/launch/config", ct);

    public Task SaveLaunchConfigurationAsync(LaunchConfiguration config, CancellationToken ct = default) =>
        PostJsonAsync("api/launch/config", config, ct);

    public async Task<PickerPathResult> PickJavaExecutableAsync(CancellationToken ct = default)
    {
        using var response = await FolderPickerHttp.GetAsync("api/pick-java", ct);
        await EnsureSuccessAsync(response, ct);
        return await response.Content.ReadFromJsonAsync<PickerPathResult>(Json, ct)
            ?? throw new InvalidOperationException("Host вернул пустой ответ при выборе Java.");
    }

    public async Task<FolderPickResult> PickServerFolderAsync(CancellationToken ct = default)
    {
        using var response = await FolderPickerHttp.GetAsync("api/app/pick-folder", ct);
        await EnsureSuccessAsync(response, ct);
        return await response.Content.ReadFromJsonAsync<FolderPickResult>(Json, ct)
            ?? throw new InvalidOperationException("Host вернул пустой ответ при выборе папки.");
    }

    public Task<DiscordLoginStart> StartDiscordLoginAsync(CancellationToken ct = default) =>
        ReadAsync<DiscordLoginStart>("api/discord/start", ct);

    public Task LogoutDiscordAsync(CancellationToken ct = default) => PostAsync("api/discord/logout", ct);

    public Task StartServerAsync(CancellationToken ct = default) => PostAsync("api/start", ct);
    public Task StopServerAsync(CancellationToken ct = default) => PostAsync("api/stop", ct);
    public Task SendServerCommandAsync(string command, CancellationToken ct = default) =>
        PostJsonAsync("api/command", new { command }, ct);

    public Task<FileListing> GetFilesAsync(string path, CancellationToken ct = default) =>
        ReadAsync<FileListing>($"api/files?path={Uri.EscapeDataString(path)}", ct);

    public Task<FileContent> ReadFileAsync(string path, CancellationToken ct = default) =>
        ReadAsync<FileContent>($"api/files/read?path={Uri.EscapeDataString(path)}", ct);

    public Task WriteFileAsync(string path, string content, CancellationToken ct = default) =>
        PostJsonAsync("api/files/write", new { path, content }, ct);

    public Task OpenFileAsync(string path, CancellationToken ct = default) =>
        PostJsonAsync("api/files/open", new { path }, ct);

    private static async Task PostJsonAsync(string path, object body, CancellationToken ct)
    {
        using var response = await Http.PostAsJsonAsync(path, body, Json, ct);
        await EnsureSuccessAsync(response, ct);
    }

    private static async Task PostAsync(string path, CancellationToken ct)
    {
        using var response = await Http.PostAsJsonAsync(path, new { }, Json, ct);
        await EnsureSuccessAsync(response, ct);
    }

    public async Task RequestTpsAsync(CancellationToken ct = default)
    {
        using var response = await Http.PostAsJsonAsync("api/monitor/tps/query", new { }, Json, ct);
        await EnsureSuccessAsync(response, ct);
    }

    public async Task<string> InstallSparkAsync(CancellationToken ct = default)
    {
        using var response = await Http.PostAsJsonAsync("api/monitor/spark/install", new { }, Json, ct);
        var body = await response.Content.ReadAsStringAsync(ct);
        if (!response.IsSuccessStatusCode) throw new InvalidOperationException(ReadError(body));
        return body;
    }

    private static async Task<T> ReadAsync<T>(string path, CancellationToken ct)
    {
        using var response = await Http.GetAsync(path, ct);
        await EnsureSuccessAsync(response, ct);
        return await response.Content.ReadFromJsonAsync<T>(Json, ct) ?? throw new InvalidOperationException("Host вернул пустой ответ.");
    }

    private static async Task EnsureSuccessAsync(HttpResponseMessage response, CancellationToken ct)
    {
        if (response.IsSuccessStatusCode) return;
        var body = await response.Content.ReadAsStringAsync(ct);
        throw new InvalidOperationException(ReadError(body));
    }

    private static string ReadError(string body)
    {
        try { return JsonDocument.Parse(body).RootElement.GetProperty("error").GetString() ?? body; }
        catch { return string.IsNullOrWhiteSpace(body) ? "Host вернул ошибку." : body; }
    }
}

public sealed record DiscordStatus(
    [property: JsonPropertyName("authorized")] bool Authorized,
    [property: JsonPropertyName("identity_verified")] bool IdentityVerified,
    [property: JsonPropertyName("name")] string? Name,
    [property: JsonPropertyName("avatar")] string? Avatar,
    [property: JsonPropertyName("message")] string? Message);

public sealed record DiscordLoginStart(
    [property: JsonPropertyName("url")] string Url);

public sealed record HostClientSettings(
    [property: JsonPropertyName("server_root")] string ServerRoot);

public sealed record FolderPickResult(
    [property: JsonPropertyName("server_root")] string? ServerRoot,
    [property: JsonPropertyName("cancelled")] bool Cancelled = false);

public sealed record PickerPathResult(
    [property: JsonPropertyName("path")] string? Path,
    [property: JsonPropertyName("cancelled")] bool Cancelled = false);

public sealed record LaunchConfiguration(
    [property: JsonPropertyName("java_path")] string JavaPath,
    [property: JsonPropertyName("xms_mb")] int XmsMb,
    [property: JsonPropertyName("xmx_mb")] int XmxMb);

public sealed record HostHello(
    [property: JsonPropertyName("protocol")] string Protocol,
    [property: JsonPropertyName("protocol_major")] int ProtocolMajor,
    [property: JsonPropertyName("app_version")] string AppVersion,
    [property: JsonPropertyName("host_pid")] int HostPid,
    [property: JsonPropertyName("auth_required")] bool AuthRequired,
    [property: JsonPropertyName("remote_access")] bool RemoteAccess);

public sealed record SparkStatus(
    [property: JsonPropertyName("supported")] bool Supported,
    [property: JsonPropertyName("core")] string Core,
    [property: JsonPropertyName("minecraft_version")] string MinecraftVersion,
    [property: JsonPropertyName("platform")] string Platform,
    [property: JsonPropertyName("built_in")] bool BuiltIn,
    [property: JsonPropertyName("installed")] bool Installed,
    [property: JsonPropertyName("file")] string? File,
    [property: JsonPropertyName("requires_restart")] bool RequiresRestart,
    [property: JsonPropertyName("target_dir")] string TargetDir,
    [property: JsonPropertyName("license")] string License);

public sealed record TpsSnapshot(
    [property: JsonPropertyName("available")] bool Available,
    [property: JsonPropertyName("tps_1m")] double? Tps1m,
    [property: JsonPropertyName("tps_5m")] double? Tps5m,
    [property: JsonPropertyName("tps_15m")] double? Tps15m,
    [property: JsonPropertyName("message")] string? Message,
    [property: JsonPropertyName("raw")] string? Raw);

public sealed record HostServerStatus(
    [property: JsonPropertyName("running")] bool Running,
    [property: JsonPropertyName("server")] HostServerInfo Server,
    [property: JsonPropertyName("logs")] string? Logs,
    [property: JsonPropertyName("root")] string? Root,
    [property: JsonPropertyName("uptime_seconds")] ulong UptimeSeconds);

public sealed record FileListing(
    [property: JsonPropertyName("path")] string Path,
    [property: JsonPropertyName("entries")] List<FileEntry> Entries);

public sealed record FileEntry(
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("dir")] bool IsDirectory,
    [property: JsonPropertyName("size")] long Size);

public sealed record FileContent(
    [property: JsonPropertyName("kind")] string Kind,
    [property: JsonPropertyName("path")] string Path,
    [property: JsonPropertyName("name")] string Name,
    [property: JsonPropertyName("content")] string? Content,
    [property: JsonPropertyName("preview")] string? Preview,
    [property: JsonPropertyName("data")] string? Data,
    [property: JsonPropertyName("mime")] string? Mime);

public sealed record HostServerInfo(
    [property: JsonPropertyName("core")] string Core,
    [property: JsonPropertyName("minecraft_version")] string MinecraftVersion,
    [property: JsonPropertyName("players_online")] int? PlayersOnline,
    [property: JsonPropertyName("max_players")] int? MaxPlayers,
    [property: JsonPropertyName("tps_warning")] string? TpsWarning);
