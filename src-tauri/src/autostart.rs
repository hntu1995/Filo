#[cfg(windows)]
pub fn set_autostart(enabled: bool) -> Result<(), String> {
    use winreg::enums::*;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu
        .create_subkey(r"Software\Microsoft\CurrentVersion\Run")
        .map_err(|e| format!("Failed to open Run registry key: {}", e))?;

    if enabled {
        let exe = std::env::current_exe()
            .map_err(|e| format!("Failed to resolve current executable: {}", e))?;
        let quoted = format!("\"{}\"", exe.display());
        key.set_value("Filo", &quoted)
            .map_err(|e| format!("Failed to set autostart registry value: {}", e))?;
    } else {
        let _ = key.delete_value("Filo");
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn set_autostart(_enabled: bool) -> Result<(), String> {
    Ok(())
}
