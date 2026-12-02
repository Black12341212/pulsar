use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use pulsar_brain::{ChatJob, ChatSink};
use pulsar_core::{model_label, AppPaths, Database, PipelineEvent, Settings, Source};

struct ProbeSink {
    events: std::sync::Mutex<Vec<PipelineEvent>>,
    sources: std::sync::Mutex<Vec<Source>>,
    tokens: std::sync::atomic::AtomicUsize,
}

impl ChatSink for ProbeSink {
    fn pipeline(&self, event: &PipelineEvent) {
        println!(
            "STAGE {:<7} {}{}",
            event.stage,
            event.label,
            event
                .detail
                .as_ref()
                .map(|detail| format!(" · {detail}"))
                .unwrap_or_default()
        );
        if let Ok(mut events) = self.events.lock() {
            events.push(event.clone());
        }
    }

    fn sources(&self, sources: &[Source]) {
        println!("SOURCES {} шт.", sources.len());
        for source in sources {
            println!(
                "  [{}] {:<22} {}",
                source.index, source.domain, source.title
            );
        }
        if let Ok(mut stored) = self.sources.lock() {
            *stored = sources.to_vec();
        }
    }

    fn token(&self, delta: &str) {
        let count = self
            .tokens
            .fetch_add(delta.chars().count(), Ordering::Relaxed)
            + delta.chars().count();
        if count / 400 != (count - delta.chars().count()) / 400 {
            println!("  … {count} символов");
        }
    }
}

#[tokio::main]
async fn main() {
    let paths = AppPaths::resolve();
    paths.ensure().expect("paths");
    let db_path = paths.tmp_dir.join("pipeline-probe.db");
    let _ = std::fs::remove_file(&db_path);
    let _ = std::fs::remove_file(db_path.with_extension("db-wal"));
    let _ = std::fs::remove_file(db_path.with_extension("db-shm"));

    let db = Database::open(&db_path).expect("db");
    let session = db
        .create_session("pipeline probe", "search")
        .expect("session");

    let mut settings = Settings::default();
    settings.source_count = 5;
    settings.research_sources = 8;
    settings.search_enabled = true;
    settings.max_tokens = 650;
    settings.temperature = 0.4;

    let text = "Vulkan или CUDA для llama.cpp на GTX 1650: что выбрать и почему?";
    let job = ChatJob {
        text: text.to_string(),
        mode: "search".to_string(),
        settings: settings.clone(),
        port: 8099,
        scout_port: None,
        model: model_label(
            settings
                .model_path
                .as_deref()
                .unwrap_or("qwen3-4b-instruct-2507-q4_k_m.gguf"),
        ),
        history: vec![],
        cancel: Arc::new(AtomicBool::new(false)),
    };

    let sink = ProbeSink {
        events: std::sync::Mutex::new(Vec::new()),
        sources: std::sync::Mutex::new(Vec::new()),
        tokens: std::sync::atomic::AtomicUsize::new(0),
    };

    let started = std::time::Instant::now();
    let result = pulsar_brain::run(job, db_path.clone(), &sink)
        .await
        .expect("pipeline");
    let elapsed = started.elapsed();

    db.add_message(&session.id, "user", text, None)
        .expect("user msg");
    db.add_message(
        &session.id,
        "assistant",
        &result.content,
        Some(&result.meta),
    )
    .expect("assistant msg");

    println!("\n=== RESULT ===");
    println!("elapsed={:.1}s", elapsed.as_secs_f64());
    println!("chars={}", result.content.chars().count());
    println!("streamed_chars={}", sink.tokens.load(Ordering::Relaxed));
    println!("tokens_per_second={:?}", result.meta.tokens_per_second);
    println!("duration_ms={:?}", result.meta.duration_ms);
    println!("queries={:?}", result.meta.queries);
    println!("sources={}", result.meta.sources.len());
    println!("cancelled={} error={:?}", result.cancelled, result.error);
    println!(
        "citations_in_text={} bracketed={}",
        result.content.matches('[').count(),
        result.content.matches("](").count()
    );

    let stored = db.list_messages(&session.id).expect("messages");
    println!(
        "db_messages={} last_role={:?}",
        stored.len(),
        stored.last().map(|m| &m.role)
    );
    let stats = db.library_stats().expect("stats");
    println!(
        "library pages={} chunks={} bytes={}",
        stats.pages, stats.chunks, stats.bytes
    );
    let found = db.library_search("Vulkan CUDA", 5).expect("library search");
    println!("fts_hits={} fts_available={}", found.len(), db.has_fts());
    for page in found.iter().take(3) {
        println!("  hit {:<20} {}", page.domain, page.title);
    }

    let answer_path = paths.logs_dir.join("pipeline-answer.md");
    std::fs::write(&answer_path, &result.content).expect("write answer");
    println!("answer_file={}", answer_path.display());
}
