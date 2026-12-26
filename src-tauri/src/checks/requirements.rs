use super::{CheckContext, Requirement};
use std::collections::BTreeSet;

/// Evaluate only frozen inputs. Detailed per-entity/dimension requirements still
/// belong in each handler; these are the declared minimum prerequisites.
pub fn unmet(requirements: &[Requirement], ctx: &CheckContext<'_>) -> Vec<String> {
    requirements.iter().filter_map(|requirement| {
        let (met, reason) = match requirement {
            Requirement::Facts => (!ctx.facts.is_empty(), "No canonical fact observations are available".into()),
            Requirement::EntityScope => (!ctx.snapshot.entities.is_empty(), "No entities match the check scope".into()),
            Requirement::SourceRecords => (!ctx.snapshot.sources.is_empty(), "No source records are available".into()),
            Requirement::AdapterContracts => (!ctx.snapshot.adapters.is_empty(), "No adapter contracts have been recorded".into()),
            Requirement::AnyModel { ids } => (ctx.facts.iter().any(|fact| ids.contains(&fact.model_id.as_str())), format!("No statement subtotal is available; expected one of {}", ids.join(", "))),
            Requirement::Model { id, periods } => {
                let observed=ctx.facts.iter().filter(|f|f.model_id==*id).map(|f|&f.period).collect::<BTreeSet<_>>();
                (observed.len()>=usize::from(*periods),format!("Required model {id} has fewer than {periods} observed periods"))
            }
            Requirement::Sources { minimum } => {
                let observed=ctx.facts.iter().flat_map(|f|&f.claims).map(|c|&c.source_id).collect::<BTreeSet<_>>();
                (observed.len()>=usize::from(*minimum),format!("Fewer than {minimum} sources have canonical observations; independent corroboration is unavailable"))
            }
            Requirement::GraphEdges { kinds } => (ctx.snapshot.edges.iter().any(|e|kinds.is_empty()||kinds.contains(&e.kind)), "No graph edges match the required relationship kinds".into()),
            Requirement::IndexedDocuments => (!ctx.snapshot.documents.is_empty(), "No indexed documents are available for claim verification".into()),
        };
        (!met).then_some(reason)
    }).collect()
}
