// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0
//! Prioritized Thompson search. At each boundary the first thread reaching
//! a PC dominates all later ones, as no transition reads a capture. Acceptance
//! cuts off lower priorities but keeps higher-priority consuming threads alive.

use alloc::vec::Vec;

use crate::plan::Budget;
use crate::tree::Condition;

use crate::compile::{Op, Program};

fn assertion(look: Condition, text: &str, at: usize) -> bool {
    let left = text[..at].chars().next_back();
    let right = text[at..].chars().next();
    let ascii = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let word = match look {
        Condition::InputStart => return left.is_none(),
        Condition::InputEnd => return right.is_none(),
        Condition::LfLineStart => return matches!(left, None | Some('\n')),
        Condition::LfLineEnd => return matches!(right, None | Some('\n')),
        Condition::AnyLineStart => {
            return matches!(left, None | Some('\n'))
                || (left == Some('\r') && right != Some('\n'));
        }
        Condition::AnyLineEnd => {
            return matches!(right, None | Some('\r'))
                || (right == Some('\n') && left != Some('\r'));
        }
        Condition::AsciiWordEdge
        | Condition::AsciiNotWordEdge
        | Condition::AsciiWordOpens
        | Condition::AsciiWordCloses
        | Condition::AsciiNoWordBehind
        | Condition::AsciiNoWordAhead => ascii as fn(char) -> bool,
        _ => crate::class::is_word,
    };
    let before = left.is_some_and(word);
    let after = right.is_some_and(word);
    match look {
        Condition::AsciiWordEdge | Condition::WordEdge => before != after,
        Condition::AsciiNotWordEdge | Condition::NotWordEdge => before == after,
        Condition::AsciiWordOpens | Condition::WordOpens => !before && after,
        Condition::AsciiWordCloses | Condition::WordCloses => before && !after,
        Condition::AsciiNoWordBehind | Condition::NoWordBehind => !before,
        Condition::AsciiNoWordAhead | Condition::NoWordAhead => !after,
        _ => unreachable!("line assertions return before word classification"),
    }
}

#[derive(Debug, Default)]
struct Frontier {
    threads: Vec<(usize, usize)>,
    slots: Vec<usize>,
}

#[derive(Debug)]
enum Pending {
    Visit(usize),
    Restore(usize, usize),
}

#[derive(Debug, Default)]
pub(crate) struct Scratch {
    seen: Vec<usize>,
    active: Frontier,
    next: Frontier,
    pending: Vec<Pending>,
    registers: Vec<usize>,
}

impl Scratch {
    // Replay the same winning path for successive blocks of capture slots.
    // This caps the live slot matrix even for a wide disjunction of captures.
    pub(crate) fn search<B: Budget>(
        &mut self,
        program: &Program,
        text: &str,
        from: usize,
        slots: &mut [usize],
        budget: &mut B,
    ) -> Result<Option<(usize, usize)>, B::Error> {
        let mut run = |base, block: &mut [usize]| {
            self.run::<false, _>(program, text, from, base, block, &mut |steps, states| {
                budget.admit(steps, states)
            })
        };
        let Some(replay) = &program.replay else {
            return run(0, slots);
        };
        slots.fill(usize::MAX);
        let mut result = None;
        let blocks = slots.chunks_mut(replay.width).zip(&replay.live);
        for (i, (block, &live)) in blocks.enumerate() {
            if live {
                result = run(i * replay.width, block)?;
                if result.is_none() {
                    return Ok(None);
                }
            }
        }
        // Group zero is the span itself, even when every subgroup vanished.
        if result.is_some() {
            Ok(result)
        } else {
            run(0, &mut [])
        }
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each instruction")]
    pub(crate) fn run<const BOOLEAN: bool, E>(
        &mut self,
        program: &Program,
        text: &str,
        from: usize,
        base: usize,
        slots: &mut [usize],
        charge: &mut impl FnMut(u64, usize) -> Result<(), E>,
    ) -> Result<Option<(usize, usize)>, E> {
        let anchored = matches!(
            program.ops[program.start],
            Op::Assert(Condition::InputStart, _)
        );
        if anchored && from != 0 {
            return Ok(None);
        }
        let width = slots.len();
        charge(program.ops.len() as u64, 1)?;
        // A refused search can leave pending branches and register restores.
        self.pending.clear();
        self.seen.clear();
        self.seen.resize(program.ops.len(), usize::MAX);
        self.active.threads.clear();
        self.active.slots.clear();
        self.registers.resize(width, usize::MAX);
        let mut answer = None;
        let mut at = from;
        loop {
            let current = text[at..].chars().next();
            if answer.is_none() && (!anchored || at == 0) {
                // Each new thread stores its offsets and loads them on entry.
                charge(2 * width as u64, self.active.threads.len() + 1)?;
                self.active.threads.push((program.start, at));
                self.active
                    .slots
                    .resize(self.active.slots.len() + width, usize::MAX);
            }
            self.next.threads.clear();
            self.next.slots.clear();
            'threads: for (i, &(pc, start)) in self.active.threads.iter().enumerate() {
                self.registers
                    .copy_from_slice(&self.active.slots[i * width..][..width]);
                self.pending.push(Pending::Visit(pc));
                while let Some(step) = self.pending.pop() {
                    let mut pc = match step {
                        Pending::Visit(pc) => pc,
                        Pending::Restore(register, old) => {
                            self.registers[register] = old;
                            continue;
                        }
                    };
                    while self.seen[pc] != at {
                        let live = self.active.threads.len() - i
                            + self.next.threads.len()
                            + self.pending.len();
                        charge(1, live)?;
                        self.seen[pc] = at;
                        match program.ops[pc] {
                            Op::Accept => {
                                if BOOLEAN {
                                    self.pending.clear();
                                    return Ok(Some((start, at)));
                                }
                                answer = Some((start, at));
                                charge(width as u64, live)?;
                                slots.copy_from_slice(&self.registers);
                                self.pending.clear();
                                break 'threads;
                            }
                            Op::Split(first, second) => {
                                charge(0, live + 1)?;
                                self.pending.push(Pending::Visit(second));
                                pc = first;
                            }
                            Op::Assert(look, to) => {
                                if !assertion(look, text, at) {
                                    break;
                                }
                                pc = to;
                            }
                            Op::Save(slot, to) => {
                                let index = slot.wrapping_sub(base);
                                if let Some(register) = self.registers.get_mut(index) {
                                    charge(0, live + 1)?;
                                    self.pending.push(Pending::Restore(index, *register));
                                    *register = at;
                                }
                                pc = to;
                            }
                            Op::Char(_, to) | Op::Class(_, to) => {
                                if current.is_some_and(|c| program.consumes(pc, c)) {
                                    charge(2 * width as u64, live)?;
                                    self.next.threads.push((to, start));
                                    self.next.slots.extend_from_slice(&self.registers);
                                }
                                break;
                            }
                        }
                    }
                }
            }
            if self.next.threads.is_empty() && (anchored || answer.is_some()) {
                break;
            }
            let Some(c) = current else { break };
            at += c.len_utf8();
            core::mem::swap(&mut self.active, &mut self.next);
        }
        Ok(answer)
    }
}

impl Program {
    pub(crate) fn consumes(&self, pc: usize, c: char) -> bool {
        match self.ops[pc] {
            Op::Char(expected, _) => c == expected,
            Op::Class(index, _) => self.classes[index].contains(c),
            _ => false,
        }
    }
}
