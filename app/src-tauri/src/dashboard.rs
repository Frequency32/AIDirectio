//! What the dashboard shows. Only numbers and names of models; nothing from a chat. Nothing is kept or sent.

use std::{path::Path, sync::Mutex};

use aidirectio_gateway::{Loaded, SOCKET, client, engines::Engine as Program};
use aidirectio_hardware::live::{Meter, Readings, disk};
use serde::Serialize;
use tauri::{AppHandle, State};

use crate::{
    chat::{Speed, Talk, title},
    engines::{chosen, installed, service_state},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Engine {
    Missing,
    /// Parts from an earlier version of AIDirectio.
    Outdated,
    Running,
    /// Stopped after ten quiet minutes. The next question starts it.
    Resting,
    Failed,
    /// Running, but it doesn't answer.
    Silent,
}

#[derive(Serialize)]
pub struct InMemory {
    #[serde(flatten)]
    model: Loaded,
    title: String,
}

#[derive(Serialize)]
pub struct Drive {
    free: u64,
    total: u64,
}

#[derive(Serialize)]
pub struct Now {
    readings: Readings,
    engine: Engine,
    /// The program that answers the next question.
    chosen: Program,
    loaded: Vec<InMemory>,
    answering: bool,
    /// The last answer since the app was opened.
    speed: Option<Speed>,
    /// Where the models are. `None` if that drive isn't connected.
    drive: Option<Drive>,
}

#[tauri::command(async)]
pub fn dashboard(app: AppHandle, meter: State<Mutex<Meter>>, talk: State<Talk>) -> Now {
    let mut engine = engine();
    let mut loaded = vec![];
    // Asking a resting Ollama would wake it.
    if engine == Engine::Running {
        match client::loaded(Path::new(SOCKET), Program::Ollama) {
            Ok(models) => loaded = models,
            Err(_) => engine = Engine::Silent,
        }
    }
    if engine != Engine::Missing && engine != Engine::Outdated {
        for program in [Program::LlamaCpp, Program::KoboldCpp] {
            if installed(program).is_some() && state(&service_state(program)) == Engine::Running {
                loaded.extend(client::loaded(Path::new(SOCKET), program).unwrap_or_default());
            }
        }
    }
    let (path, own_folder) = aidirectio_helper::models_folder();
    let here = !own_folder || path.is_dir();
    Now {
        readings: meter.lock().expect("no panics").look(!loaded.is_empty()),
        engine,
        chosen: chosen(&app),
        answering: talk.is_answering(),
        speed: talk.speed(),
        drive: path
            .ancestors()
            .filter(|_| here)
            .find_map(disk)
            .map(|(free, total)| Drive { free, total }),
        loaded: loaded
            .into_iter()
            .map(|model| InMemory {
                title: title(&model.source, &model.name),
                model,
            })
            .collect(),
    }
}

#[tauri::command(async)]
pub fn unload_models() -> Result<(), String> {
    client::unload(Path::new(SOCKET))
}

fn engine() -> Engine {
    if aidirectio_helper::installed().is_none() {
        return Engine::Missing;
    }
    if !aidirectio_helper::up_to_date() {
        return Engine::Outdated;
    }
    state(&service_state(Program::Ollama))
}

fn state(word: &str) -> Engine {
    match word.trim() {
        "active" => Engine::Running,
        "failed" => Engine::Failed,
        _ => Engine::Resting,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_running_engine_is_asked() {
        assert_eq!(state("active\n"), Engine::Running);
        assert_eq!(state("failed\n"), Engine::Failed);
        for word in ["inactive\n", "activating\n", "deactivating\n", ""] {
            assert_eq!(state(word), Engine::Resting);
        }
    }
}
