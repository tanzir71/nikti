use crate::{
    index::database::Database,
    playbooks::{
        bind,
        run::{self, PlaybookResult},
    },
};

pub fn read(reference: &Database) -> Result<Vec<PlaybookResult>, String> {
    ["saibor", "repo_rate"]
        .into_iter()
        .map(|concept| run::execute(reference, &bind::concept_answer(concept, None, false)?))
        .collect()
}
