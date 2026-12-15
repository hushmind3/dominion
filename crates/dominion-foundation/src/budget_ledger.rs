//! Hierarchical budget ledger with reserve (hold) -> settle accounting.
//!
//! Why this exists: checking each child agent's budget in isolation is not
//! enough. Siblings can each stay under their own cap while their sum
//! exceeds the parent, and a per-call limit says nothing about cumulative
//! spend. This ledger makes overspend structurally impossible instead of
//! detectable after the fact:
//!
//! * Opening a child account *carves* the child's limit out of the parent's
//!   available balance. The sum of sibling limits can therefore never
//!   exceed the parent, no matter how many children are spawned.
//! * Spending is two-phase. `hold` reserves an upper-bound amount before
//!   the work runs (admission), `settle` records the actual amount after
//!   and releases the remainder. Concurrent spenders see each other's
//!   holds, so they cannot collectively overrun the account.
//! * Holds carry a client idempotency key: retrying the same hold returns
//!   the same reservation instead of double-reserving, and reusing a key
//!   with different parameters is a conflict, not a silent second hold.
//! * Holds expire. A crashed or abandoned spender cannot lock budget
//!   forever; `sweep_expired` releases holds past their deadline. Time is
//!   injected (`now_ms`) so behaviour is deterministic under test.
//! * All arithmetic is checked. Overflow is an error, never a wrap.
//!
//! Units are opaque `u64` (tokens, micro-currency, operation counts — the
//! caller decides). The ledger is in-memory and single-owner; callers that
//! need concurrency wrap it in their own lock so that admission and
//! revocation share one serial order.

use std::collections::HashMap;

pub type AccountId = u64;
pub type HoldId = u64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    UnknownAccount(AccountId),
    UnknownHold(HoldId),
    /// Requested amount exceeds what the account can currently commit.
    InsufficientAvailable { requested: u64, available: u64 },
    /// Same idempotency key reused with different parameters.
    IdempotencyConflict,
    /// Settle amount exceeds the hold plus any free balance that could
    /// cover the excess. Fail-closed: nothing is recorded.
    SettleExceedsHold { held: u64, actual: u64 },
    /// Hold already settled/released/expired; the operation cannot apply.
    HoldClosed(HoldId),
    /// Account still has open holds or open children.
    AccountBusy(AccountId),
    Overflow,
    ZeroAmount,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HoldState {
    Open,
    Settled { actual: u64 },
    Released,
    Expired,
}

#[derive(Debug, Clone)]
struct Hold {
    account: AccountId,
    amount: u64,
    expires_at_ms: u64,
    state: HoldState,
}

#[derive(Debug, Clone)]
struct Account {
    parent: Option<AccountId>,
    limit: u64,
    /// Sum of settled actuals on this account itself.
    settled: u64,
    /// Sum of limits carved out for currently open children.
    carved_for_children: u64,
    open_children: u64,
    closed: bool,
}

impl Account {
    /// Balance this account can still commit to new holds or new children,
    /// given the sum of its own open holds.
    fn available(&self, open_holds: u64) -> u64 {
        self.limit
            .saturating_sub(self.settled)
            .saturating_sub(self.carved_for_children)
            .saturating_sub(open_holds)
    }
}

#[derive(Debug, Default)]
pub struct BudgetLedger {
    accounts: HashMap<AccountId, Account>,
    holds: HashMap<HoldId, Hold>,
    /// (account, idempotency key) -> hold, for open and settled holds.
    idempotency: HashMap<(AccountId, String), HoldId>,
    next_account: AccountId,
    next_hold: HoldId,
}

impl BudgetLedger {
    pub fn new() -> Self {
        Self::default()
    }

    fn open_holds_sum(&self, account: AccountId) -> u64 {
        self.holds
            .values()
            .filter(|h| h.account == account && h.state == HoldState::Open)
            .fold(0u64, |acc, h| acc.saturating_add(h.amount))
    }

    /// Open a root account (no parent) with the given total limit.
    pub fn open_root(&mut self, limit: u64) -> Result<AccountId, LedgerError> {
        if limit == 0 {
            return Err(LedgerError::ZeroAmount);
        }
        self.next_account += 1;
        let id = self.next_account;
        self.accounts.insert(
            id,
            Account {
                parent: None,
                limit,
                settled: 0,
                carved_for_children: 0,
                open_children: 0,
                closed: false,
            },
        );
        Ok(id)
    }

    /// Open a child account, carving `limit` out of the parent's available
    /// balance. Fails if the parent cannot cover it — this is what stops
    /// sibling limits from summing past the parent.
    pub fn open_child(
        &mut self,
        parent: AccountId,
        limit: u64,
    ) -> Result<AccountId, LedgerError> {
        if limit == 0 {
            return Err(LedgerError::ZeroAmount);
        }
        let available = {
            let p = self
                .accounts
                .get(&parent)
                .filter(|a| !a.closed)
                .ok_or(LedgerError::UnknownAccount(parent))?;
            p.available(self.open_holds_sum(parent))
        };
        if limit > available {
            return Err(LedgerError::InsufficientAvailable {
                requested: limit,
                available,
            });
        }
        let p = self.accounts.get_mut(&parent).expect("checked above");
        p.carved_for_children = p
            .carved_for_children
            .checked_add(limit)
            .ok_or(LedgerError::Overflow)?;
        p.open_children += 1;

        self.next_account += 1;
        let id = self.next_account;
        self.accounts.insert(
            id,
            Account {
                parent: Some(parent),
                limit,
                settled: 0,
                carved_for_children: 0,
                open_children: 0,
                closed: false,
            },
        );
        Ok(id)
    }

    /// Reserve `amount` on `account` until `expires_at_ms`. Admission point:
    /// if this succeeds, the amount is guaranteed available at settle time
    /// regardless of what other spenders do meanwhile.
    ///
    /// `idempotency_key`: retrying with the same key and same amount
    /// returns the existing hold; same key with a different amount is
    /// `IdempotencyConflict`.
    pub fn hold(
        &mut self,
        account: AccountId,
        amount: u64,
        expires_at_ms: u64,
        idempotency_key: &str,
    ) -> Result<HoldId, LedgerError> {
        if amount == 0 {
            return Err(LedgerError::ZeroAmount);
        }
        if let Some(existing) = self
            .idempotency
            .get(&(account, idempotency_key.to_string()))
            .copied()
        {
            let h = &self.holds[&existing];
            if h.amount != amount {
                return Err(LedgerError::IdempotencyConflict);
            }
            return match h.state {
                HoldState::Open | HoldState::Settled { .. } => Ok(existing),
                HoldState::Released | HoldState::Expired => {
                    Err(LedgerError::HoldClosed(existing))
                }
            };
        }
        let available = {
            let a = self
                .accounts
                .get(&account)
                .filter(|a| !a.closed)
                .ok_or(LedgerError::UnknownAccount(account))?;
            a.available(self.open_holds_sum(account))
        };
        if amount > available {
            return Err(LedgerError::InsufficientAvailable {
                requested: amount,
                available,
            });
        }
        self.next_hold += 1;
        let id = self.next_hold;
        self.holds.insert(
            id,
            Hold {
                account,
                amount,
                expires_at_ms,
                state: HoldState::Open,
            },
        );
        self.idempotency
            .insert((account, idempotency_key.to_string()), id);
        Ok(id)
    }

    /// Record the actual spend for a hold and release the unspent remainder.
    /// `actual` may exceed the held amount only if the account's free
    /// balance covers the excess; otherwise fail-closed and the hold stays
    /// open. Settling twice with the same actual is a no-op (idempotent
    /// retry); with a different actual it is a conflict.
    pub fn settle(&mut self, hold: HoldId, actual: u64) -> Result<(), LedgerError> {
        let h = self
            .holds
            .get(&hold)
            .cloned()
            .ok_or(LedgerError::UnknownHold(hold))?;
        match h.state {
            HoldState::Settled { actual: prev } => {
                if prev == actual {
                    return Ok(());
                }
                return Err(LedgerError::IdempotencyConflict);
            }
            HoldState::Released | HoldState::Expired => {
                return Err(LedgerError::HoldClosed(hold));
            }
            HoldState::Open => {}
        }
        if actual > h.amount {
            let excess = actual - h.amount;
            let a = &self.accounts[&h.account];
            // Free balance excludes this hold itself; other open holds and
            // child carves stay protected.
            let others = self.open_holds_sum(h.account) - h.amount;
            let free = a.available(others + h.amount);
            if excess > free {
                return Err(LedgerError::SettleExceedsHold {
                    held: h.amount,
                    actual,
                });
            }
        }
        let a = self.accounts.get_mut(&h.account).expect("hold account");
        a.settled = a.settled.checked_add(actual).ok_or(LedgerError::Overflow)?;
        self.holds.get_mut(&hold).expect("checked above").state =
            HoldState::Settled { actual };
        Ok(())
    }

    /// Release a hold without spending (work cancelled before admission of
    /// any effect). Releasing an already released/expired hold is a no-op;
    /// releasing a settled hold is an error.
    pub fn release(&mut self, hold: HoldId) -> Result<(), LedgerError> {
        let h = self
            .holds
            .get_mut(&hold)
            .ok_or(LedgerError::UnknownHold(hold))?;
        match h.state {
            HoldState::Open => {
                h.state = HoldState::Released;
                Ok(())
            }
            HoldState::Released | HoldState::Expired => Ok(()),
            HoldState::Settled { .. } => Err(LedgerError::HoldClosed(hold)),
        }
    }

    /// Expire every open hold whose deadline has passed, returning their
    /// amounts to the available balance. Returns how many holds expired.
    /// Settled amounts are never touched: expiry only frees reservations
    /// for work that never reported back.
    pub fn sweep_expired(&mut self, now_ms: u64) -> usize {
        let mut expired = 0;
        for h in self.holds.values_mut() {
            if h.state == HoldState::Open && h.expires_at_ms <= now_ms {
                h.state = HoldState::Expired;
                expired += 1;
            }
        }
        expired
    }

    /// Close an account with no open holds and no open children. The
    /// unspent part of its carved limit returns to the parent; the settled
    /// part is charged to the parent permanently, so closing a child can
    /// never refund money that was actually spent.
    pub fn close_account(&mut self, account: AccountId) -> Result<(), LedgerError> {
        let (parent, limit, settled) = {
            let a = self
                .accounts
                .get(&account)
                .filter(|a| !a.closed)
                .ok_or(LedgerError::UnknownAccount(account))?;
            if a.open_children > 0 || self.open_holds_sum(account) > 0 {
                return Err(LedgerError::AccountBusy(account));
            }
            (a.parent, a.limit, a.settled)
        };
        if let Some(parent) = parent {
            let p = self.accounts.get_mut(&parent).expect("parent exists");
            p.carved_for_children = p.carved_for_children.saturating_sub(limit);
            p.open_children = p.open_children.saturating_sub(1);
            // Charge what the child subtree actually spent (its own settled
            // plus what its closed children already charged into it).
            p.settled = p.settled.checked_add(settled).ok_or(LedgerError::Overflow)?;
        }
        self.accounts.get_mut(&account).expect("checked above").closed = true;
        Ok(())
    }

    /// Currently committable balance of an account.
    pub fn available(&self, account: AccountId) -> Result<u64, LedgerError> {
        let a = self
            .accounts
            .get(&account)
            .filter(|a| !a.closed)
            .ok_or(LedgerError::UnknownAccount(account))?;
        Ok(a.available(self.open_holds_sum(account)))
    }

    /// Total settled (actually spent) on this account, including amounts
    /// charged up from closed children.
    pub fn settled(&self, account: AccountId) -> Result<u64, LedgerError> {
        self.accounts
            .get(&account)
            .map(|a| a.settled)
            .ok_or(LedgerError::UnknownAccount(account))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sibling_limits_cannot_sum_past_parent() {
        let mut l = BudgetLedger::new();
        let root = l.open_root(100).unwrap();
        let _a = l.open_child(root, 60).unwrap();
        // Second sibling asking 60 must fail: 60 + 60 > 100.
        assert_eq!(
            l.open_child(root, 60),
            Err(LedgerError::InsufficientAvailable {
                requested: 60,
                available: 40
            })
        );
        let _b = l.open_child(root, 40).unwrap();
        assert_eq!(l.available(root).unwrap(), 0);
    }

    #[test]
    fn concurrent_holds_cannot_overrun() {
        let mut l = BudgetLedger::new();
        let root = l.open_root(100).unwrap();
        let h1 = l.hold(root, 70, 1_000, "k1").unwrap();
        // Only 30 left while h1 is open, even though nothing settled yet.
        assert!(matches!(
            l.hold(root, 40, 1_000, "k2"),
            Err(LedgerError::InsufficientAvailable { available: 30, .. })
        ));
        let h2 = l.hold(root, 30, 1_000, "k2").unwrap();
        l.settle(h1, 50).unwrap(); // releases 20 back
        assert_eq!(l.available(root).unwrap(), 20);
        l.settle(h2, 30).unwrap();
        assert_eq!(l.settled(root).unwrap(), 80);
        assert_eq!(l.available(root).unwrap(), 20);
    }

    #[test]
    fn hold_retry_is_idempotent_and_conflict_is_rejected() {
        let mut l = BudgetLedger::new();
        let root = l.open_root(100).unwrap();
        let h = l.hold(root, 10, 1_000, "same").unwrap();
        assert_eq!(l.hold(root, 10, 2_000, "same").unwrap(), h);
        assert_eq!(l.available(root).unwrap(), 90); // not double-reserved
        assert_eq!(
            l.hold(root, 11, 1_000, "same"),
            Err(LedgerError::IdempotencyConflict)
        );
    }

    #[test]
    fn settle_retry_same_actual_ok_different_actual_conflict() {
        let mut l = BudgetLedger::new();
        let root = l.open_root(100).unwrap();
        let h = l.hold(root, 10, 1_000, "k").unwrap();
        l.settle(h, 7).unwrap();
        l.settle(h, 7).unwrap();
        assert_eq!(l.settled(root).unwrap(), 7);
        assert_eq!(l.settle(h, 8), Err(LedgerError::IdempotencyConflict));
    }

    #[test]
    fn settle_over_hold_needs_free_balance() {
        let mut l = BudgetLedger::new();
        let root = l.open_root(100).unwrap();
        let h = l.hold(root, 10, 1_000, "k").unwrap();
        // Excess 5 is covered by free balance.
        l.settle(h, 15).unwrap();
        assert_eq!(l.available(root).unwrap(), 85);

        let h2 = l.hold(root, 80, 1_000, "k2").unwrap();
        // Free balance is 5; actual 90 needs excess 10 -> fail-closed,
        // hold stays open and nothing is recorded.
        assert_eq!(
            l.settle(h2, 90),
            Err(LedgerError::SettleExceedsHold {
                held: 80,
                actual: 90
            })
        );
        assert_eq!(l.settled(root).unwrap(), 15);
        l.settle(h2, 80).unwrap();
    }

    #[test]
    fn expired_hold_frees_budget_but_settled_stays() {
        let mut l = BudgetLedger::new();
        let root = l.open_root(100).unwrap();
        let h = l.hold(root, 90, 500, "k").unwrap();
        assert_eq!(l.sweep_expired(499), 0);
        assert_eq!(l.sweep_expired(500), 1);
        assert_eq!(l.available(root).unwrap(), 100);
        // Settling an expired hold is refused: the reservation is gone.
        assert_eq!(l.settle(h, 10), Err(LedgerError::HoldClosed(h)));
    }

    #[test]
    fn closing_child_refunds_unspent_but_charges_spent() {
        let mut l = BudgetLedger::new();
        let root = l.open_root(100).unwrap();
        let child = l.open_child(root, 60).unwrap();
        let h = l.hold(child, 25, 1_000, "k").unwrap();
        l.settle(h, 25).unwrap();
        // Busy while a hold is open.
        let h2 = l.hold(child, 5, 1_000, "k2").unwrap();
        assert_eq!(l.close_account(child), Err(LedgerError::AccountBusy(child)));
        l.release(h2).unwrap();
        l.close_account(child).unwrap();
        // 35 unspent returns, 25 spent stays charged: available 75.
        assert_eq!(l.available(root).unwrap(), 75);
        assert_eq!(l.settled(root).unwrap(), 25);
    }

    #[test]
    fn grandchild_spend_charges_through_each_close() {
        let mut l = BudgetLedger::new();
        let root = l.open_root(100).unwrap();
        let child = l.open_child(root, 80).unwrap();
        let grand = l.open_child(child, 50).unwrap();
        let h = l.hold(grand, 50, 1_000, "k").unwrap();
        l.settle(h, 40).unwrap();
        l.close_account(grand).unwrap();
        assert_eq!(l.settled(child).unwrap(), 40);
        l.close_account(child).unwrap();
        assert_eq!(l.settled(root).unwrap(), 40);
        assert_eq!(l.available(root).unwrap(), 60);
    }

    #[test]
    fn zero_and_unknown_are_rejected() {
        let mut l = BudgetLedger::new();
        assert_eq!(l.open_root(0), Err(LedgerError::ZeroAmount));
        let root = l.open_root(10).unwrap();
        assert_eq!(l.hold(root, 0, 1, "k"), Err(LedgerError::ZeroAmount));
        assert_eq!(
            l.hold(999, 1, 1, "k"),
            Err(LedgerError::UnknownAccount(999))
        );
        assert_eq!(l.settle(999, 1), Err(LedgerError::UnknownHold(999)));
    }
}
