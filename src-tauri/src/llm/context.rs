use crate::contracts::{CarriedSlot, ContextBlockKind, ContextBlockTrace, ContextTrace};

use super::{
    client::{ChatMessage, ClientError},
    policy::CallSite,
    prompts::PromptSpec,
    tokens::TokenCounter,
};

#[derive(Debug, Clone)]
pub struct Block {
    pub kind: ContextBlockKind,
    pub priority: u8,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct TokenBudget {
    pub input: usize,
}

pub fn assemble(
    site: CallSite,
    prompt: &PromptSpec,
    blocks: Vec<Block>,
    budget: TokenBudget,
    counter: &dyn TokenCounter,
    resolved_text: &str,
    carried: &[CarriedSlot],
) -> Result<(Vec<ChatMessage>, ContextTrace), ClientError> {
    let example_tokens = prompt.example.map_or(0, |(user, assistant)| {
        counter.count(user) + counter.count(assistant) + 16
    });
    let fixed = counter.count(prompt.system) + 8 + example_tokens;
    let required = blocks
        .iter()
        .filter(|block| block.priority == 0)
        .flat_map(|block| block.items.iter())
        .map(|item| counter.count(item) + 2)
        .sum::<usize>();
    if fixed.saturating_add(required) > budget.input {
        return Err(ClientError::Limits(format!(
            "Required prompt blocks need {} tokens but the role cap is {}",
            fixed.saturating_add(required),
            budget.input
        )));
    }

    let mut used = fixed;
    let mut kept = vec![Vec::<String>::new(); blocks.len()];
    let mut traces = Vec::with_capacity(blocks.len());
    let mut order = (0..blocks.len()).collect::<Vec<_>>();
    order.sort_by_key(|index| blocks[*index].priority);
    for index in order {
        let block = &blocks[index];
        let mut token_count = 0;
        let mut dropped = 0;
        for item in &block.items {
            let cost = counter.count(item) + 2;
            token_count += cost;
            if block.priority == 0 || used.saturating_add(cost) <= budget.input {
                kept[index].push(item.clone());
                used = used.saturating_add(cost);
            } else {
                dropped += 1;
            }
        }
        traces.push(ContextBlockTrace {
            kind: block.kind,
            tokens: token_count,
            kept: kept[index].len(),
            dropped,
        });
    }
    traces.sort_by_key(|trace| block_order(trace.kind));
    let mut messages = vec![ChatMessage {
        role: "system".into(),
        content: prompt.system.into(),
    }];
    if let Some((user, assistant)) = prompt.example {
        messages.push(ChatMessage {
            role: "user".into(),
            content: user.into(),
        });
        messages.push(ChatMessage {
            role: "assistant".into(),
            content: assistant.into(),
        });
    }
    let mut ordered = (0..blocks.len()).collect::<Vec<_>>();
    ordered.sort_by_key(|index| block_order(blocks[*index].kind));
    let content = ordered
        .into_iter()
        .filter_map(|index| {
            let items = &kept[index];
            (!items.is_empty())
                .then(|| format!("{}:\n{}", block_label(blocks[index].kind), items.join("\n")))
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    messages.push(ChatMessage {
        role: "user".into(),
        content,
    });
    Ok((
        messages,
        ContextTrace {
            site: format!("{site:?}").to_ascii_lowercase(),
            prompt_id: prompt.id.into(),
            prompt_version: prompt.version,
            budget: budget.input,
            counted: used,
            blocks: traces,
            resolved_text: resolved_text.into(),
            carried: carried.to_vec(),
        },
    ))
}

fn block_order(kind: ContextBlockKind) -> u8 {
    match kind {
        ContextBlockKind::System => 0,
        ContextBlockKind::ThreadState => 1,
        ContextBlockKind::Evidence => 2,
        ContextBlockKind::DerivedFacts => 3,
        ContextBlockKind::PriorClaims => 4,
        ContextBlockKind::RecentTurns => 5,
        ContextBlockKind::DocumentBrief => 6,
        ContextBlockKind::Candidates => 7,
        ContextBlockKind::Question => 8,
    }
}

fn block_label(kind: ContextBlockKind) -> &'static str {
    match kind {
        ContextBlockKind::System => "Instructions",
        ContextBlockKind::ThreadState => "Thread subject",
        ContextBlockKind::Evidence => "Evidence cards",
        ContextBlockKind::DerivedFacts => "Derived facts",
        ContextBlockKind::PriorClaims => "Earlier claims",
        ContextBlockKind::RecentTurns => "Recent turns",
        ContextBlockKind::DocumentBrief => "Document brief",
        ContextBlockKind::Candidates => "Candidates",
        ContextBlockKind::Question => "Question",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::llm::{policy::CallSite, prompts, tokens::EstimatedTokenCounter};

    #[test]
    fn trims_low_priority_items_without_cutting_required_blocks() {
        let blocks = vec![
            Block {
                kind: ContextBlockKind::Evidence,
                priority: 2,
                items: vec!["evidence ".repeat(80), "drop me ".repeat(80)],
            },
            Block {
                kind: ContextBlockKind::Question,
                priority: 0,
                items: vec!["What changed?".into()],
            },
        ];
        let (_, trace) = assemble(
            CallSite::Grounding,
            &prompts::GROUNDING,
            blocks,
            TokenBudget { input: 500 },
            &EstimatedTokenCounter,
            "What changed?",
            &[],
        )
        .unwrap();
        assert!(trace.blocks.iter().any(|block| block.dropped > 0));
        assert_eq!(
            trace
                .blocks
                .iter()
                .find(|block| block.kind == ContextBlockKind::Question)
                .unwrap()
                .kept,
            1
        );
    }

    #[test]
    fn twenty_evidence_cards_fit_by_dropping_whole_cards_and_keep_question_last() {
        let blocks = vec![
            Block {
                kind: ContextBlockKind::Evidence,
                priority: 2,
                items: (1..=20)
                    .map(|index| format!("E{index}: {}", "reported evidence ".repeat(60)))
                    .collect(),
            },
            Block {
                kind: ContextBlockKind::Question,
                priority: 0,
                items: vec!["What changed?".into()],
            },
        ];
        let (messages, trace) = assemble(
            CallSite::Grounding,
            &prompts::GROUNDING,
            blocks,
            TokenBudget { input: 3_178 },
            &EstimatedTokenCounter,
            "What changed?",
            &[],
        )
        .unwrap();
        let evidence = trace
            .blocks
            .iter()
            .find(|block| block.kind == ContextBlockKind::Evidence)
            .unwrap();
        assert!(evidence.kept > 0);
        assert!(evidence.dropped > 0);
        assert!(trace.counted <= trace.budget);
        assert!(
            messages
                .last()
                .unwrap()
                .content
                .ends_with("Question:\nWhat changed?")
        );
    }
}
