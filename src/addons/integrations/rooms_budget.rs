//! Room turn budget ledger: hold/settle accounting for one room
//! turn. Split from rooms.rs (audit recovery); execution stays in
//! the parent, money-like accounting lives here.

pub(super) fn max_turns_ceiling() -> usize {
    std::env::var("DOMINION_MAX_ROOM_TURNS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(100_000)
}

/// Live budget ledger for one room turn. Speakers run sequentially on this
/// task, so the ledger is turn-local and needs no lock. Each speaker call is
/// admitted by a hold (output cap + input estimate, capped at what remains)
/// and settled with the actual session-usage delta afterwards; the older
/// post-hoc `used >= token_budget` checks stay as a safety net for usage the
/// ledger cannot see. A failed hold means the budget is exhausted and the
/// caller ends the turn on the same `token_budget` path as those checks.
pub(super) struct RoomTurnBudget {
    pub(super) ledger: dominion_foundation::budget_ledger::BudgetLedger,
    pub(super) account: dominion_foundation::budget_ledger::AccountId,
    /// Idempotency key -> (hold, estimate). The capped hold amount depends
    /// on the balance at reserve time, so a retry cannot recompute it from
    /// the estimate alone; remember it here instead.
    pub(super) holds: std::collections::HashMap<
        String,
        (dominion_foundation::budget_ledger::HoldId, u64),
    >,
}

impl RoomTurnBudget {
    pub(super) fn open(token_budget: u64) -> Option<Self> {
        let mut ledger = dominion_foundation::budget_ledger::BudgetLedger::new();
        let account = ledger.open_root(token_budget).ok()?;
        Some(Self { ledger, account, holds: Default::default() })
    }

    /// Reserve the expected upper bound for one speaker call. The amount is
    /// capped at the remaining balance so a small leftover still admits one
    /// last speaker (matching the pre-ledger gate); it only fails when
    /// nothing remains. `step` must be unique per attempt within the turn:
    /// it is part of the idempotency key.
    pub(super) fn reserve(
        &mut self,
        session_id: &str,
        agent_id: &str,
        step: u64,
        output_cap: u64,
        input_estimate: u64,
    ) -> Result<
        dominion_foundation::budget_ledger::HoldId,
        dominion_foundation::budget_ledger::LedgerError,
    > {
        let estimate = output_cap.saturating_add(input_estimate);
        let key = format!("{session_id}:{agent_id}:{step}");
        if let Some((hold, previous)) = self.holds.get(&key) {
            return if *previous == estimate {
                Ok(*hold)
            } else {
                Err(dominion_foundation::budget_ledger::LedgerError::IdempotencyConflict)
            };
        }
        let available = self.ledger.available(self.account)?;
        let amount = estimate.min(available);
        // Expiry only matters to `sweep_expired`, which a turn-local ledger
        // never runs; the deadline just bounds a leaked hold's lifetime if
        // this ever moves to shared ownership.
        let expires_at_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis() as u64)
            .unwrap_or(0)
            .saturating_add(60 * 60 * 1_000);
        let hold = self.ledger.hold(self.account, amount, expires_at_ms, &key)?;
        self.holds.insert(key, (hold, estimate));
        Ok(hold)
    }

    /// Record the actual usage delta. An overrun past the whole remaining
    /// budget cannot be represented in the ledger, so it settles at the
    /// budget ceiling: available drops to zero, the next reserve fails, and
    /// the turn ends. The true total stays in session usage, which the
    /// post-hoc safety-net checks read.
    pub(super) fn settle(
        &mut self,
        hold: dominion_foundation::budget_ledger::HoldId,
        actual: u64,
    ) -> Result<(), dominion_foundation::budget_ledger::LedgerError> {
        use dominion_foundation::budget_ledger::LedgerError;
        match self.ledger.settle(hold, actual) {
            Err(LedgerError::SettleExceedsHold { held, .. }) => {
                let ceiling = held.saturating_add(self.ledger.available(self.account)?);
                self.ledger.settle(hold, ceiling)
            }
            result => result,
        }
    }
}

