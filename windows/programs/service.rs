//! Служба KR4V3R: работает с правами системы, окно программы только просит её.

#[cfg(windows)]
mod service {
    use std::ffi::OsString;
    use std::time::Duration;

    use kr4v3r::ipc::Request;
    use kr4v3r::log;
    use kr4v3r::win::controller::Controller;
    use kr4v3r::win::{pipe, setup};
    use tokio_util::sync::CancellationToken;
    use windows_service::service::*;
    use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
    use windows_service::{define_windows_service, service_dispatcher};

    define_windows_service!(entry, service_main);

    pub fn main() {
        let command = std::env::args().nth(1).unwrap_or_default();
        let result = match command.as_str() {
            "service" => service_dispatcher::start(setup::SERVICE, entry).map_err(|e| e.to_string()),
            "install" => setup::install(),
            "uninstall" => setup::stop(true),
            "stop" => setup::stop(false),
            "start" => setup::start(),
            // Диагностика: kr4v3r-service ask status
            "ask" => ask(&std::env::args().nth(2).unwrap_or_default()),
            _ => Err("команды: install, uninstall, start, stop, ask status|connect|disconnect|logs".into()),
        };
        if let Err(error) = result {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }

    fn ask(what: &str) -> Result<(), String> {
        // «-»: готовый запрос JSON из стандартного ввода.
        let json = if what == "-" {
            std::io::read_to_string(std::io::stdin()).map_err(|e| e.to_string())?
        } else {
            format!(r#"{{"cmd":"{what}"}}"#)
        };
        let request: Request = serde_json::from_str(json.trim_start_matches('\u{feff}').trim()).map_err(|e| e.to_string())?;
        println!("{}", serde_json::to_string(&pipe::ask(&request)?).map_err(|e| e.to_string())?);
        Ok(())
    }

    fn service_main(_: Vec<OsString>) {
        let stop = CancellationToken::new();
        let on_stop = stop.clone();
        let handler = move |event| match event {
            ServiceControl::Stop | ServiceControl::Shutdown => {
                on_stop.cancel();
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        };
        let Ok(handle) = service_control_handler::register(setup::SERVICE, handler) else { return };
        let report = |state, code| {
            let _ = handle.set_service_status(ServiceStatus {
                service_type: ServiceType::OWN_PROCESS,
                current_state: state,
                controls_accepted: if state == ServiceState::Running {
                    ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
                } else {
                    ServiceControlAccept::empty()
                },
                exit_code: ServiceExitCode::Win32(code),
                checkpoint: 0,
                wait_hint: Duration::from_secs(10),
                process_id: None,
            });
        };
        report(ServiceState::Running, 0);
        let result = run(stop);
        if let Err(error) = &result {
            log!("Служба остановлена: {error}");
        }
        report(ServiceState::Stopped, u32::from(result.is_err()));
    }

    fn run(stop: CancellationToken) -> Result<(), String> {
        let dir = setup::data_dir()?;
        kr4v3r::log::init(dir.join("service.log"));
        // Полуживая служба хуже упавшей: упавшую Windows перезапустит и вернёт VPN.
        std::panic::set_hook(Box::new(|info| {
            log!("Внутренняя ошибка: {info}");
            std::process::abort();
        }));
        log!("Служба KR4V3R {} запущена", env!("CARGO_PKG_VERSION"));
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        runtime.block_on(async {
            let controller = Controller::new(dir);
            let vpn = tokio::spawn(controller.clone().supervise(stop.clone()));
            let served = pipe::serve(controller, stop.clone()).await;
            stop.cancel();
            let _ = vpn.await;
            served
        })?;
        runtime.shutdown_timeout(Duration::from_secs(2));
        Ok(())
    }
}

#[cfg(windows)]
fn main() {
    service::main()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Эта программа работает только в Windows");
}
