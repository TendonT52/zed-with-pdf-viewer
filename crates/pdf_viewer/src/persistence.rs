use std::path::PathBuf;

use db::{
    query,
    sqlez::{domain::Domain, thread_safe_connection::ThreadSafeConnection},
    sqlez_macros::sql,
};
use workspace::{ItemId, WorkspaceDb, WorkspaceId};

pub struct PdfViewerDb(ThreadSafeConnection);

impl Domain for PdfViewerDb {
    const NAME: &str = stringify!(PdfViewerDb);

    const MIGRATIONS: &[&str] = &[
        sql!(
            CREATE TABLE pdf_viewers (
                workspace_id INTEGER,
                item_id INTEGER UNIQUE,

                pdf_path BLOB,
                view_state TEXT,

                PRIMARY KEY(workspace_id, item_id),
                FOREIGN KEY(workspace_id) REFERENCES workspaces(workspace_id)
                ON DELETE CASCADE
            ) STRICT;
        ),
        // Item ids are only unique within one run of the app, so a tab in another
        // workspace can reuse one. With `item_id` unique on its own, saving that tab
        // replaced the other workspace's row and its PDF could no longer be restored.
        sql!(
            CREATE TABLE pdf_viewers_by_workspace (
                workspace_id INTEGER,
                item_id INTEGER,

                pdf_path BLOB,
                view_state TEXT,

                PRIMARY KEY(workspace_id, item_id),
                FOREIGN KEY(workspace_id) REFERENCES workspaces(workspace_id)
                ON DELETE CASCADE
            ) STRICT;
            INSERT INTO pdf_viewers_by_workspace (workspace_id, item_id, pdf_path, view_state)
                SELECT workspace_id, item_id, pdf_path, view_state FROM pdf_viewers;
            DROP TABLE pdf_viewers;
            ALTER TABLE pdf_viewers_by_workspace RENAME TO pdf_viewers;
        ),
    ];
}

db::static_connection!(PdfViewerDb, [WorkspaceDb]);

impl PdfViewerDb {
    query! {
        pub async fn save_pdf(
            item_id: ItemId,
            workspace_id: WorkspaceId,
            pdf_path: PathBuf,
            view_state: String
        ) -> Result<()> {
            INSERT OR REPLACE INTO pdf_viewers(item_id, workspace_id, pdf_path, view_state)
            VALUES (?, ?, ?, ?)
        }
    }

    query! {
        pub fn get_pdf(item_id: ItemId, workspace_id: WorkspaceId) -> Result<Option<(PathBuf, String)>> {
            SELECT pdf_path, view_state
            FROM pdf_viewers
            WHERE item_id = ? AND workspace_id = ?
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    async fn keeps_tabs_with_the_same_id_in_different_workspaces() {
        // The PDF table refers to workspaces, so the test database needs both.
        let db = PdfViewerDb(
            db::open_test_db::<(WorkspaceDb, PdfViewerDb)>(
                "keeps_tabs_with_the_same_id_in_different_workspaces",
            )
            .await,
        );
        db.write(|connection| {
            connection.exec("INSERT INTO workspaces(workspace_id) VALUES (1), (2)")?()
        })
        .await
        .unwrap();
        let (first, second) = (WorkspaceId::from_i64(1), WorkspaceId::from_i64(2));
        let item_id: ItemId = 7;

        db.save_pdf(item_id, first, PathBuf::from("/a.pdf"), "{}".into())
            .await
            .unwrap();
        db.save_pdf(item_id, second, PathBuf::from("/b.pdf"), "{}".into())
            .await
            .unwrap();

        assert_eq!(
            db.get_pdf(item_id, first).unwrap(),
            Some((PathBuf::from("/a.pdf"), "{}".to_string()))
        );
        assert_eq!(
            db.get_pdf(item_id, second).unwrap(),
            Some((PathBuf::from("/b.pdf"), "{}".to_string()))
        );
    }
}
