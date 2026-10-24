// SPDX-License-Identifier: MPL-2.0

const MIB: u64 = 1_048_576;

#[derive(Debug, PartialEq, Eq)]
pub enum BudgetStatus {
    WithinEstimatedBudget,
    ExceedsEstimatedBudget,
    Unverified,
}

impl BudgetStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::WithinEstimatedBudget => "within_estimated_budget",
            Self::ExceedsEstimatedBudget => "exceeds_estimated_budget",
            Self::Unverified => "unverified",
        }
    }
}

pub struct Evaluation {
    pub model_bytes: u64,
    pub overhead_bytes: u64,
    pub reserve_bytes: u64,
    pub required_bytes: u64,
    pub available_bytes: Option<u64>,
    pub status: BudgetStatus,
}

pub fn evaluate(
    model_bytes: u64,
    overhead_mib: u64,
    reserve_mib: u64,
    available_bytes: Option<u64>,
) -> Result<Evaluation, &'static str> {
    if model_bytes == 0 {
        return Err("model size must be greater than zero");
    }
    let overhead_bytes = overhead_mib
        .checked_mul(MIB)
        .ok_or("overhead calculation overflow")?;
    let reserve_bytes = reserve_mib
        .checked_mul(MIB)
        .ok_or("reserve calculation overflow")?;
    let required_bytes = model_bytes
        .checked_add(overhead_bytes)
        .and_then(|bytes| bytes.checked_add(reserve_bytes))
        .ok_or("combined memory requirement overflow")?;

    let status = match available_bytes {
        Some(available) if available >= required_bytes => BudgetStatus::WithinEstimatedBudget,
        Some(_) => BudgetStatus::ExceedsEstimatedBudget,
        None => BudgetStatus::Unverified,
    };

    Ok(Evaluation {
        model_bytes,
        overhead_bytes,
        reserve_bytes,
        required_bytes,
        available_bytes,
        status,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_boundary_passes() {
        let result = evaluate(100, 0, 0, Some(100)).unwrap();
        assert_eq!(result.status, BudgetStatus::WithinEstimatedBudget);
    }

    #[test]
    fn insufficient_budget_is_not_a_pass() {
        let result = evaluate(101, 0, 0, Some(100)).unwrap();
        assert_eq!(result.status, BudgetStatus::ExceedsEstimatedBudget);
    }

    #[test]
    fn unknown_available_memory_stays_unknown() {
        let result = evaluate(100, 0, 0, None).unwrap();
        assert_eq!(result.status, BudgetStatus::Unverified);
    }

    #[test]
    fn overflow_is_an_error_not_a_fit() {
        assert!(evaluate(u64::MAX, 1, 1, Some(u64::MAX)).is_err());
        assert!(evaluate(0, 1, 1, Some(u64::MAX)).is_err());
        assert!(evaluate(1, u64::MAX, 0, Some(100)).is_err());
    }

    #[test]
    fn budget_monotonicity_holds_for_explicit_assumptions() {
        for size in [1, 1024, 1024 * 1024, 4 * 1024 * 1024] {
            let base = evaluate(size, 0, 0, Some(10 * 1024 * 1024)).unwrap();
            let overhead = evaluate(size, 1, 0, Some(10 * 1024 * 1024)).unwrap();
            let reserved = evaluate(size, 1, 2, Some(10 * 1024 * 1024)).unwrap();
            assert!(base.required_bytes < overhead.required_bytes);
            assert!(overhead.required_bytes < reserved.required_bytes);
        }
    }

    #[test]
    fn units_are_binary_mib() {
        let result = evaluate(1, 1, 2, Some(10_000_000)).unwrap();
        assert_eq!(result.required_bytes, 3_145_729);
        assert_eq!(result.overhead_bytes, 1_048_576);
    }
}
