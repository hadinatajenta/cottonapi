use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};

use cottonapi_core::{Collection, Request};
use cottonapi_engine::{CollectionRunReport, ExecutionContext, HttpEngine, RunOptions, StreamEvent};
use eframe::egui;
use tokio::runtime::{Builder, Runtime};
use tokio::sync::watch;

pub struct InFlightRequest {
    pub tab_id: u64,
    pub gen: u64,
    pub rx: mpsc::Receiver<StreamEvent>,
    cancel_tx: watch::Sender<bool>,
}

impl InFlightRequest {
    pub fn cancel(&self) {
        let _ = self.cancel_tx.send(true);
    }
}

pub struct InFlightRun {
    pub rx: mpsc::Receiver<Result<CollectionRunReport, String>>,
}

pub struct EngineRunner {
    runtime: Runtime,
    engine: Arc<HttpEngine>,
}

impl EngineRunner {
    pub fn new() -> Result<Self, String> {
        let runtime = Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|err| format!("failed to start async runtime: {err}"))?;
        let engine =
            HttpEngine::new().map_err(|err| format!("failed to initialize HTTP engine: {err}"))?;
        Ok(Self {
            runtime,
            engine: Arc::new(engine),
        })
    }

    pub fn start_request(
        &self,
        tab_id: u64,
        gen: u64,
        request: Request,
        context: ExecutionContext,
        ctx: egui::Context,
    ) -> InFlightRequest {
        let (tx, rx) = mpsc::channel();
        let (cancel_tx, cancel_rx) = watch::channel(false);
        let engine = Arc::clone(&self.engine);
        self.runtime.spawn(async move {
            let terminal_sent = Arc::new(AtomicBool::new(false));
            let terminal_flag = Arc::clone(&terminal_sent);
            let event_tx = tx.clone();
            let event_ctx = ctx.clone();

            let result = engine
                .execute_streaming(&request, &context, cancel_rx, move |event| {
                    if matches!(
                        event,
                        StreamEvent::Completed(_)
                            | StreamEvent::Cancelled
                            | StreamEvent::Error(_)
                    ) {
                        terminal_flag.store(true, Ordering::SeqCst);
                    }
                    let _ = event_tx.send(event);
                    event_ctx.request_repaint();
                })
                .await;

            if !terminal_sent.load(Ordering::SeqCst) {
                let fallback = match result {
                    Ok(response) => StreamEvent::Completed(Box::new(response)),
                    Err(err) => StreamEvent::Error(err.to_string()),
                };
                let _ = tx.send(fallback);
            }
            ctx.request_repaint();
        });
        InFlightRequest {
            tab_id,
            gen,
            rx,
            cancel_tx,
        }
    }

    pub fn start_collection_run(
        &self,
        collection: Collection,
        env_name: Option<String>,
        options: RunOptions,
        ctx: egui::Context,
    ) -> InFlightRun {
        let (tx, rx) = mpsc::channel();
        let engine = Arc::clone(&self.engine);
        self.runtime.spawn(async move {
            let report = engine
                .run_collection(&collection, env_name.as_deref(), &options)
                .await;
            let _ = tx.send(Ok(report));
            ctx.request_repaint();
        });
        InFlightRun { rx }
    }
}
