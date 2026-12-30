use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail};
use bmc_nix::types::PackageIndex;
use bmc_store_publish::{index, pipeline, releases, screenshots, store_list::StoreList};
use clap::{Parser, Subcommand};

const RELEASE_BASE: &str = "https://github.com/gurisko/open-deck/releases/download";

#[derive(Debug, Parser)]
#[command(about = "Build and publish the App Store from app-store/store.toml")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Validate the store list and refuse names the core server uses for anything but a widget.
    Check {
        #[arg(long)]
        store: PathBuf,
        /// A core server's package index (repeatable).
        #[arg(long = "core-index")]
        core_indexes: Vec<PathBuf>,
    },
    /// Build every entry into OUT/<TAG>/ (snapshot assets) and OUT/app-store/ (the index), unsigned.
    Build {
        #[arg(long)]
        store: PathBuf,
        #[arg(long)]
        work: PathBuf,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        tag: String,
        /// Where release assets download from; a file:// folder for a dry run.
        #[arg(long, default_value = RELEASE_BASE)]
        release_base: String,
        /// Public half of the cache key `sign` will use; the index trusts it.
        #[arg(long)]
        cache_public_key: String,
        /// Build PACKAGE from this checkout instead of fetching it (repeatable).
        #[arg(long = "source", value_name = "PACKAGE=DIR", value_parser = parse_source)]
        sources: Vec<(String, PathBuf)>,
        /// The commit the store list was read at.
        #[arg(long)]
        commit: Option<String>,
    },
    /// Sign what `build` wrote: every narinfo with the cache key, the index with the index key.
    Sign {
        /// The store list `build` read, from this checkout.
        #[arg(long)]
        store: PathBuf,
        /// Scratch space for unpacking the NARs.
        #[arg(long)]
        work: PathBuf,
        #[arg(long)]
        tag: String,
        /// As given to `build`.
        #[arg(long, default_value = RELEASE_BASE)]
        release_base: String,
        /// As given to `build`.
        #[arg(long)]
        commit: Option<String>,
        /// OUT/<TAG>/ from `build`.
        #[arg(long)]
        snapshot: PathBuf,
        /// OUT/app-store/ from `build`.
        #[arg(long)]
        pointer: PathBuf,
        /// Nix binary-cache secret key that signs the narinfos.
        #[arg(long)]
        cache_secret_key: PathBuf,
        /// Ed25519 secret key that signs the index.
        #[arg(long)]
        index_secret_key: PathBuf,
    },
    /// Refuse TAG unless it is a snapshot tag; with --release, also refuse an
    /// existing release an earlier attempt of this run did not create.
    CheckTag {
        #[arg(long)]
        tag: String,
        /// `gh release view TAG --json tagName,name,isPrerelease,targetCommitish` output.
        #[arg(long, requires = "commit")]
        release: Option<PathBuf>,
        /// The commit this run publishes.
        #[arg(long)]
        commit: Option<String>,
    },
    /// Print the tag of the next snapshot release.
    NextTag {
        /// Today, as YYYY.MM.DD.
        #[arg(long)]
        date: String,
        /// The repository's release tags, one per line.
        #[arg(long)]
        existing: PathBuf,
    },
    /// Print the snapshot release tags to delete, one per line.
    Prune {
        #[arg(long)]
        existing: PathBuf,
        /// The snapshot the pointer release now names.
        #[arg(long)]
        current: String,
        #[arg(long, default_value_t = 5)]
        keep: usize,
    },
}

fn parse_source(value: &str) -> Result<(String, PathBuf), String> {
    value
        .split_once('=')
        .map(|(package, dir)| (package.to_owned(), PathBuf::from(dir)))
        .ok_or_else(|| format!("expected PACKAGE=DIR, got {value:?}"))
}

fn read_tags(path: &Path) -> anyhow::Result<Vec<String>> {
    Ok(std::fs::read_to_string(path)
        .with_context(|| format!("reading {}", path.display()))?
        .lines()
        .map(str::trim)
        .filter(|tag| !tag.is_empty())
        .map(ToOwned::to_owned)
        .collect())
}

fn check(store: &Path, core_indexes: &[PathBuf]) -> anyhow::Result<()> {
    let list = StoreList::load(store)?;
    let store_dir = store
        .parent()
        .context("the store list has no parent folder")?;
    for path in list
        .widgets
        .iter()
        .flat_map(|entry| entry.screenshot_paths(store_dir))
    {
        let png = std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
        screenshots::decode(&png).with_context(|| format!("screenshot {}", path.display()))?;
    }
    let core = core_indexes
        .iter()
        .map(|path| {
            let text =
                std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
            serde_json::from_slice::<PackageIndex>(&text)
                .with_context(|| format!("parsing the core index {}", path.display()))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    let overlaps = index::core_overlaps(&list, &core);
    for shared in &overlaps.shared_widgets {
        eprintln!(
            "warning: the core server also offers {} {}; a Deck installs the newer build, the core server's on a tie",
            shared.package, shared.core_version
        );
    }
    if !overlaps.refused.is_empty() {
        for refused in &overlaps.refused {
            eprintln!(
                "error: {} is a core package ({:?}) and cannot be a store widget",
                refused.package, refused.core_category
            );
        }
        bail!("the store list uses core package names");
    }
    println!("{} store widgets, all valid", list.widgets.len());
    Ok(())
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Commands::Check {
            store,
            core_indexes,
        } => check(&store, &core_indexes),
        Commands::Build {
            store,
            work,
            out,
            tag,
            release_base,
            cache_public_key,
            sources,
            commit,
        } => {
            let summary = pipeline::build(&pipeline::BuildOptions {
                store_list: store,
                work_dir: work,
                out_dir: out,
                tag,
                release_base,
                cache_public_key,
                sources: sources.into_iter().collect::<BTreeMap<_, _>>(),
                commit,
            })?;
            println!("{}", serde_json::to_string_pretty(&summary)?);
            Ok(())
        }
        Commands::Sign {
            store,
            work,
            tag,
            release_base,
            commit,
            snapshot,
            pointer,
            cache_secret_key,
            index_secret_key,
        } => {
            let summary = pipeline::sign(&pipeline::SignOptions {
                store_list: store,
                work_dir: work,
                release_base,
                tag,
                commit,
                snapshot_dir: snapshot,
                pointer_dir: pointer,
                cache_secret_key,
                index_secret_key,
            })?;
            println!("{}", serde_json::to_string_pretty(&summary)?);
            Ok(())
        }
        Commands::CheckTag {
            tag,
            release,
            commit,
        } => {
            releases::check_snapshot_tag(&tag)?;
            if let Some(path) = release {
                let existing: releases::ExistingRelease = serde_json::from_slice(
                    &std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?,
                )
                .with_context(|| format!("parsing {}", path.display()))?;
                releases::check_existing_release(
                    &tag,
                    &existing,
                    &commit.expect("BUG: clap requires --commit with --release"),
                )?;
            }
            Ok(())
        }
        Commands::NextTag { date, existing } => {
            println!(
                "{}",
                releases::next_snapshot_tag(&date, &read_tags(&existing)?)?
            );
            Ok(())
        }
        Commands::Prune {
            existing,
            current,
            keep,
        } => {
            for tag in releases::snapshots_to_prune(&read_tags(&existing)?, &current, keep)? {
                println!("{tag}");
            }
            Ok(())
        }
    }
}
