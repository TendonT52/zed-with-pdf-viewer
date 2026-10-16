use std::{path::PathBuf, sync::Arc, time::Duration};

use anyhow::{Context as _, Result};
use futures::channel::oneshot;
use gpui::{
    App, AppContext as _, AsyncApp, Context, Entity, EventEmitter, Subscription, Task, WeakEntity,
};
use language::{DiskState, File as _};
use pdfium_worker::{DocumentInfo, PdfWorker};
use project::{Project, ProjectEntryId, ProjectPath};
use util::{ResultExt as _, rel_path::RelPath};
use worktree::{Entry, File, LoadedBinaryFile, Worktree};

/// Wait for writes to settle before reloading, so a tool rewriting the file in
/// several steps (LaTeX, Typst, exporters) produces one reload, not several.
const RELOAD_DEBOUNCE: Duration = Duration::from_millis(150);

pub enum PdfItemEvent {
    /// The file was renamed, moved or deleted.
    FileHandleChanged,
    /// The document was re-parsed from disk; page geometry may have changed.
    Reloaded,
}

/// A PDF file opened in the project, parsed and kept open by the Pdfium worker.
pub struct PdfItem {
    project: WeakEntity<Project>,
    file: Arc<File>,
    document: Arc<DocumentInfo>,
    /// Increments every time the document is reloaded from disk.
    generation: u64,
    reload_task: Option<Task<()>>,
    _worktree_subscription: Subscription,
}

impl EventEmitter<PdfItemEvent> for PdfItem {}

/// Whether `path` names a PDF file.
///
/// When a single file is opened on its own (from Finder or `zed file.pdf`), the file
/// is the worktree root and its project path is empty, so the extension has to come
/// from the worktree's absolute path instead.
pub fn is_pdf_file(project: &Entity<Project>, path: &ProjectPath, cx: &App) -> bool {
    let extension = path.path.extension().map(str::to_owned).or_else(|| {
        let worktree = project.read(cx).worktree_for_id(path.worktree_id, cx)?;
        let abs_path = worktree.read(cx).abs_path();
        Some(abs_path.extension()?.to_str()?.to_owned())
    });
    extension.is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
}

/// Parses `bytes` in the Pdfium worker.
pub async fn open_document(bytes: Vec<u8>) -> Result<DocumentInfo> {
    let worker = PdfWorker::global()?;
    let (tx, rx) = oneshot::channel();
    worker.open(bytes, move |result| {
        tx.send(result).ok();
    });
    rx.await.context("the Pdfium worker stopped")?
}

fn file_for_entry(
    entry: &Entry,
    worktree: Entity<Worktree>,
    is_local: bool,
    fallback_disk_state: DiskState,
) -> File {
    File {
        disk_state: entry
            .mtime
            .map_or(fallback_disk_state, |mtime| DiskState::Present {
                mtime,
                size: entry.size,
            }),
        is_local,
        entry_id: Some(entry.id),
        path: entry.path.clone(),
        worktree,
        is_private: entry.is_private,
    }
}

/// The file's name for messages. A file opened on its own is the root of its
/// worktree, so its project path is empty and the name comes from the worktree.
fn display_name(worktree: &Entity<Worktree>, path: &RelPath, cx: &AsyncApp) -> String {
    worktree.read_with(cx, |worktree, _| {
        worktree
            .absolutize(path)
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.as_unix_str().to_owned())
    })
}

/// Reads the file's bytes: from disk in local worktrees, downloaded from the
/// remote host otherwise.
async fn read_file(
    project: WeakEntity<Project>,
    worktree: Entity<Worktree>,
    path: Arc<RelPath>,
    cx: &mut AsyncApp,
) -> Result<LoadedBinaryFile> {
    let name = display_name(&worktree, &path, cx);
    let loaded = if worktree.read_with(cx, |worktree, _| worktree.is_local()) {
        worktree
            .update(cx, |worktree, cx| worktree.load_binary_file(&path, cx))
            .await?
    } else {
        let worktree_id = worktree.read_with(cx, |worktree, _| worktree.id());
        // Starting a download of a file cancels an unfinished one of the same
        // file, which is what a reload superseding an earlier reload wants.
        let downloaded = project
            .update(cx, |project, cx| {
                project.download_file_content(worktree_id, path.clone(), cx)
            })?
            .await
            .with_context(|| format!("downloading {name} from the remote host"))?;
        // Right after connecting, as when a session is restored, this side's
        // worktree may not have the file's entry yet; the host described it.
        let file = worktree.read_with(cx, |snapshot, cx| match snapshot.entry_for_path(&path) {
            Some(entry) => Ok(file_for_entry(
                entry,
                worktree.clone(),
                false,
                DiskState::New,
            )),
            None => File::from_proto(
                downloaded
                    .file
                    .with_context(|| format!("{name} not found on the remote host"))?,
                worktree.clone(),
                cx,
            ),
        })?;
        LoadedBinaryFile {
            file: Arc::new(file),
            content: downloaded.content,
        }
    };
    anyhow::ensure!(!loaded.content.is_empty(), "{name} is empty");
    Ok(loaded)
}

impl PdfItem {
    async fn load(
        project: Entity<Project>,
        path: ProjectPath,
        cx: &mut AsyncApp,
    ) -> Result<Entity<Self>> {
        let worktree = project
            .read_with(cx, |project, cx| {
                project.worktree_for_id(path.worktree_id, cx)
            })
            .context("worktree not found")?;
        let loaded = read_file(project.downgrade(), worktree.clone(), path.path, cx).await?;
        let document = Arc::new(open_document(loaded.content).await?);

        Ok(cx.new(|cx| {
            let subscription = cx.subscribe(&worktree, Self::on_worktree_event);
            Self {
                project: project.downgrade(),
                file: loaded.file,
                document,
                generation: 0,
                reload_task: None,
                _worktree_subscription: subscription,
            }
        }))
    }

    pub fn document(&self) -> &Arc<DocumentInfo> {
        &self.document
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn file(&self) -> &Arc<File> {
        &self.file
    }

    /// The file's absolute path on this computer, or `None` in remote projects.
    pub fn abs_path(&self, cx: &App) -> Option<PathBuf> {
        Some(self.file.as_local()?.abs_path(cx))
    }

    /// The file's absolute path on the machine that has it: this computer in
    /// local projects, the remote host in remote ones. `open_abs_path` opens it
    /// again in the same project.
    pub fn path_on_host(&self, cx: &App) -> PathBuf {
        self.file.worktree.read(cx).absolutize(&self.file.path)
    }

    /// Opens the PDF at `abs_path`, a path from `path_on_host`, in `project`.
    pub async fn open_abs_path(
        project: Entity<Project>,
        abs_path: PathBuf,
        cx: &mut AsyncApp,
    ) -> Result<Entity<Self>> {
        let (worktree, relative_path) = project
            .update(cx, |project, cx| {
                project.find_or_create_worktree(abs_path, false, cx)
            })
            .await
            .context("path not found")?;
        let project_path = ProjectPath {
            worktree_id: worktree.read_with(cx, |worktree, _| worktree.id()),
            path: relative_path,
        };
        cx.update(|cx| <Self as project::ProjectItem>::try_open(&project, &project_path, cx))
            .context("not a PDF file")?
            .await
    }

    pub fn project_path(&self, cx: &App) -> ProjectPath {
        ProjectPath {
            worktree_id: self.file.worktree_id(cx),
            path: self.file.path().clone(),
        }
    }

    pub fn is_deleted(&self) -> bool {
        self.file.disk_state().is_deleted()
    }

    fn on_worktree_event(
        &mut self,
        worktree: Entity<Worktree>,
        event: &worktree::Event,
        cx: &mut Context<Self>,
    ) {
        let worktree::Event::UpdatedEntries(changes) = event else {
            return;
        };
        let affects_us = changes.iter().any(|(path, entry_id, _)| {
            Some(*entry_id) == self.file.entry_id || path == self.file.path()
        });
        if affects_us {
            self.refresh_file(&worktree, cx);
        }
    }

    fn refresh_file(&mut self, worktree: &Entity<Worktree>, cx: &mut Context<Self>) {
        let worktree_ref = worktree.read(cx);
        let entry = self
            .file
            .entry_id
            .and_then(|entry_id| worktree_ref.entry_for_id(entry_id))
            .or_else(|| worktree_ref.entry_for_path(self.file.path()));

        let new_file = match entry {
            Some(entry) => file_for_entry(
                entry,
                worktree.clone(),
                worktree_ref.is_local(),
                self.file.disk_state,
            ),
            None => File {
                disk_state: DiskState::Deleted,
                ..(*self.file).clone()
            },
        };
        if new_file == *self.file {
            return;
        }

        // A file described by the host before the worktree had its entry has no
        // size, so a changed size alone doesn't mean the content changed.
        let content_changed = new_file.disk_state.mtime().is_some()
            && new_file.disk_state.mtime() != self.file.disk_state.mtime();
        self.file = Arc::new(new_file);
        cx.emit(PdfItemEvent::FileHandleChanged);
        cx.notify();
        if content_changed {
            self.schedule_reload(cx);
        }
    }

    fn schedule_reload(&mut self, cx: &mut Context<Self>) {
        let project = self.project.clone();
        let worktree = self.file.worktree.clone();
        let path = self.file.path.clone();
        self.reload_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(RELOAD_DEBOUNCE).await;
            let name = display_name(&worktree, &path, cx);

            // A partially written file fails to parse; keep showing the previous
            // version, the next filesystem event will retry.
            let Some(document) = async {
                let loaded = read_file(project, worktree, path, cx).await?;
                open_document(loaded.content).await
            }
            .await
            .with_context(|| format!("reloading {name}"))
            .log_err() else {
                return;
            };
            this.update(cx, |this, cx| {
                let previous = std::mem::replace(&mut this.document, Arc::new(document));
                this.generation += 1;
                if let Ok(worker) = PdfWorker::global() {
                    worker.close(previous.id);
                }
                cx.emit(PdfItemEvent::Reloaded);
                cx.notify();
            })
            .ok();
        }));
    }
}

impl Drop for PdfItem {
    fn drop(&mut self) {
        if let Ok(worker) = PdfWorker::global() {
            worker.close(self.document.id);
        }
    }
}

impl project::ProjectItem for PdfItem {
    fn try_open(
        project: &Entity<Project>,
        path: &ProjectPath,
        cx: &mut App,
    ) -> Option<Task<Result<Entity<Self>>>> {
        if !is_pdf_file(project, path, cx) {
            return None;
        }
        let project = project.clone();
        let path = path.clone();
        Some(cx.spawn(async move |cx| Self::load(project, path, cx).await))
    }

    fn entry_id(&self, _: &App) -> Option<ProjectEntryId> {
        self.file.entry_id
    }

    fn project_path(&self, cx: &App) -> Option<ProjectPath> {
        Some(self.project_path(cx))
    }

    fn is_dirty(&self) -> bool {
        false
    }
}
