use std::path::{Path, PathBuf};

const WORLD_1: &str = "key.keyboard.world.1";
const WORLD_2: &str = "key.keyboard.world.2";
const PREFER_WAYLAND_ARG: &str = "-DMC_DEBUG_PREFER_WAYLAND=true";
const ONECONFIG_KEYBINDS: &str = "minecraft-keybinds.json";

/// The name this launch gives the extra ISO key next to left shift. SDL always
/// says `world.1`, but GLFW says `world.2` on Windows and native Wayland
pub(super) fn iso_key_name<'a>(
    libraries: impl IntoIterator<Item = &'a str>,
    jvm_args: &[String],
) -> &'static str {
    let sdl = libraries
        .into_iter()
        .any(|name| name.starts_with("org.lwjgl:lwjgl-sdl:"));
    let wayland = cfg!(target_os = "linux") && jvm_args.iter().any(|arg| arg == PREFER_WAYLAND_ARG);
    iso_key_name_for(sdl, cfg!(windows), wayland)
}

fn iso_key_name_for(sdl: bool, windows: bool, wayland: bool) -> &'static str {
    if !sdl && (windows || wayland) {
        WORLD_2
    } else {
        WORLD_1
    }
}

/// Keybinds synced from another OS or saved by another game version can use the
/// other name, which this launch would never report
pub(super) async fn translate_iso_key(game_dir: &Path, name: &str) {
    for path in keybind_files(game_dir).await {
        let Ok(text) = polyio::read_to_string(&path).await else {
            continue;
        };
        let Some(updated) = translated(&text, name) else {
            continue;
        };
        match polyio::write_atomic(&path, updated).await {
            Ok(()) => tracing::info!(path = %path.display(), name, "translated the ISO key bind"),
            Err(err) => {
                tracing::warn!(path = %path.display(), error = %err, "could not translate the ISO key bind");
            }
        }
    }
}

async fn keybind_files(game_dir: &Path) -> Vec<PathBuf> {
    let mut files = vec![
        game_dir.join("options.txt"),
        game_dir.join("config").join(ONECONFIG_KEYBINDS),
    ];
    if let Ok(mut profiles) = tokio::fs::read_dir(game_dir.join("profiles")).await {
        while let Ok(Some(profile)) = profiles.next_entry().await {
            files.push(profile.path().join(ONECONFIG_KEYBINDS));
        }
    }
    files
}

// Only one of the two names can ever be pressed in a given launch, so nothing
// that works gets rebound here
fn translated(text: &str, name: &str) -> Option<String> {
    let other = if name == WORLD_1 { WORLD_2 } else { WORLD_1 };
    text.contains(other).then(|| text.replace(other, name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_glfw_on_windows_or_wayland_uses_the_second_name() {
        assert_eq!(iso_key_name_for(false, true, false), WORLD_2);
        assert_eq!(iso_key_name_for(false, false, true), WORLD_2);
        assert_eq!(iso_key_name_for(false, false, false), WORLD_1);
        assert_eq!(iso_key_name_for(true, true, false), WORLD_1);
        assert_eq!(iso_key_name_for(true, false, true), WORLD_1);
    }

    #[test]
    fn sdl_is_found_in_the_libraries() {
        let sdl = ["org.lwjgl:lwjgl:3.4.3", "org.lwjgl:lwjgl-sdl:3.4.3"];
        assert_eq!(iso_key_name(sdl, &[]), WORLD_1);

        let glfw = ["org.lwjgl:lwjgl:3.4.1", "org.lwjgl:lwjgl-glfw:3.4.1"];
        let expected = if cfg!(windows) { WORLD_2 } else { WORLD_1 };
        assert_eq!(iso_key_name(glfw, &[]), expected);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn preferring_wayland_changes_the_name_on_glfw() {
        let args = [PREFER_WAYLAND_ARG.to_string()];
        assert_eq!(iso_key_name(["org.lwjgl:lwjgl-glfw:3.4.1"], &args), WORLD_2);
        assert_eq!(iso_key_name(["org.lwjgl:lwjgl-sdl:3.4.3"], &args), WORLD_1);
    }

    #[test]
    fn only_the_other_name_is_replaced() {
        let linux =
            "fov:0.0\r\nkey_key.swapOffhand:key.keyboard.world.1\nkey_key.drop:key.keyboard.q\n";
        let windows =
            "fov:0.0\r\nkey_key.swapOffhand:key.keyboard.world.2\nkey_key.drop:key.keyboard.q\n";
        assert_eq!(translated(linux, WORLD_2).as_deref(), Some(windows));
        assert_eq!(translated(windows, WORLD_1).as_deref(), Some(linux));
        assert_eq!(translated(linux, WORLD_1), None);
        assert_eq!(translated("lastServer:", WORLD_1), None);
    }

    #[tokio::test]
    async fn every_keybind_file_is_translated() {
        let dir = polyio::tempdir().await.unwrap();
        let root = dir.dir_path();
        let files = [
            "options.txt",
            "config/minecraft-keybinds.json",
            "profiles/pvp/minecraft-keybinds.json",
        ];
        for file in files {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, format!("\"{WORLD_1}\"")).unwrap();
        }

        translate_iso_key(root, WORLD_2).await;

        for file in files {
            assert_eq!(
                std::fs::read_to_string(root.join(file)).unwrap(),
                format!("\"{WORLD_2}\"")
            );
        }
    }
}
