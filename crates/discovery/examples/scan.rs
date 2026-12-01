use cottonapi_discovery::{discover_with_stats, DiscoveryOptions};
use std::path::PathBuf;

fn main() {
    let root = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/Users/erendt/BRI"));

    let options = DiscoveryOptions::default();
    match discover_with_stats(&root, &options) {
        Ok((output, stats)) => {
            println!("root: {}", root.display());
            println!("repos detected: {}", stats.repos);
            println!("files scanned: {}", stats.files_scanned);
            println!("max_files limit hit: {}", stats.limit_hit);
            println!("requests per extractor:");
            for (extractor, count) in &stats.extractor_counts {
                println!("  {extractor}: {count}");
            }
            println!("total requests: {}", output.collection.request_count());
            println!("duplicates removed: {}", stats.duplicates);
            println!("warnings: {}", output.warnings.len());
            println!("first requests:");
            let mut names = Vec::new();
            output.collection.root.for_each_request(&mut |request| {
                if names.len() < 10 {
                    names.push(request.name.clone());
                }
            });
            for name in names {
                println!("  {name}");
            }
        }
        Err(error) => {
            eprintln!("discovery failed: {error}");
            std::process::exit(1);
        }
    }
}
