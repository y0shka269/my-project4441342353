use serde_json::Value;
#[cfg(windows)]
use serde_json::json;
use std::path::Path;

pub fn pick_server_folder(initial: &Path) -> Result<Value, String> {
    #[cfg(windows)]
    {
        let dialog = rfd::FileDialog::new().set_title("Выберите папку Minecraft-сервера");
        let dialog = if initial.is_dir() { dialog.set_directory(initial) } else { dialog };
        return Ok(match dialog.pick_folder() {
            Some(path) => json!({"path": path.to_string_lossy()}),
            None => json!({"cancelled": true}),
        });
    }
    #[cfg(not(windows))]
    {
        let _ = initial;
        Err("Выбор папки через системное окно доступен в Windows-приложении Haven.".into())
    }
}

pub fn pick_server_jar() -> Result<Value, String> {
    #[cfg(windows)]
    {
        return Ok(match rfd::FileDialog::new()
            .set_title("Выберите файл ядра Minecraft (.jar)")
            .add_filter("Java archive", &["jar"])
            .pick_file()
        {
            Some(path) => json!({"path": path.to_string_lossy()}),
            None => json!({"cancelled": true}),
        });
    }
    #[cfg(not(windows))]
    {
        Err("Выбор файла через системное окно доступен в Windows-приложении Haven.".into())
    }
}

pub fn pick_java_executable() -> Result<Value, String> {
    #[cfg(windows)]
    {
        return Ok(match rfd::FileDialog::new()
            .set_title("Выберите Java executable")
            .add_filter("Java executable", &["exe"])
            .pick_file()
        {
            Some(path) => json!({"path": path.to_string_lossy()}),
            None => json!({"cancelled": true}),
        });
    }
    #[cfg(not(windows))]
    {
        Err("Выбор Java через системное окно доступен в Windows-приложении Haven.".into())
    }
}
