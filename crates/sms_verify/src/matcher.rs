//! Matching a parsed SMS to a pending transaction, for MiraclePay.
//!
//! Original clean-room implementation for MiraclePay v0.0.1.
//!
//! When a payment-confirmation SMS arrives (forwarded by the Android
//! app or received from a gateway short code), the verification
//! engine has already turned its text into a [`ParsedSms`]. This
//! module decides which — if any — still-open [`Transaction`] that
//! SMS is evidence for, so the caller can settle exactly one
//! transaction and never settle the same SMS twice.
//!
//! The decision is deliberately conservative and explainable:
//!
//! 1. A transaction id that has already been consumed by an earlier
//!    SMS is a [`MatchOutcome::Duplicate`], checked before anything
//!    else so a replayed SMS can never match a second transaction.
//! 2. Only transactions still awaiting payment —
//!    [`TxStatus::Pending`] or [`TxStatus::Processing`] — are
//!    candidates. Completed, failed, refunded, and expired
//!    transactions are invisible to the matcher.
//! 3. Each candidate is scored by [`score_candidate`]. A score of at
//!    least 80 is an [`MatchOutcome::Exact`] match; at least 50 with
//!    a confirmed amount and currency is a
//!    [`MatchOutcome::Probable`] match; anything else is
//!    [`MatchOutcome::NoMatch`].
//!
//! Amounts are compared in minor units only, and only when the SMS
//! actually carried an amount: a missing amount never matches.

use std::collections::HashSet;

use miraclepay_domain::transaction::{Transaction, TxStatus};
use miraclepay_gateways::types::GatewayId;

use crate::types::ParsedSms;

/// Score at or above which a candidate is an exact match.
const EXACT_THRESHOLD: u32 = 80;
/// Score at or above which a candidate (with amount and currency
/// confirmed) is a probable match.
const PROBABLE_THRESHOLD: u32 = 50;

/// The outcome of trying to match one parsed SMS against the set of
/// pending transactions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchOutcome {
    /// The SMS certainly belongs to the transaction with this id:
    /// either the provider transaction id matches, or the amount and
    /// the sender number both match.
    Exact(String),
    /// The SMS probably belongs to the transaction with this id:
    /// the amount and currency match, but the sender differs or was
    /// not present in the SMS, so a human (or a further check)
    /// should confirm before settling.
    Probable(String),
    /// No pending transaction is a plausible owner of this SMS.
    NoMatch,
    /// This SMS's transaction id has already been used to verify an
    /// earlier payment; the SMS must not be applied again.
    Duplicate,
}

/// Whether `tx` is still open enough for an SMS to settle it.
fn is_candidate(tx: &Transaction) -> bool {
    matches!(tx.status, TxStatus::Pending | TxStatus::Processing)
}

/// Whether two optional strings are both present, non-blank, and
/// equal after trimming surrounding whitespace.
fn both_present_and_equal(a: &Option<String>, b: &Option<String>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => {
            let (a, b) = (a.trim(), b.trim());
            !a.is_empty() && a == b
        }
        _ => false,
    }
}

/// Whether the SMS amount is present and equals the transaction
/// amount, in minor units.
fn amount_matches(parsed: &ParsedSms, tx: &Transaction) -> bool {
    match parsed.amount_minor {
        Some(amount_minor) => amount_minor == tx.amount.amount_minor,
        None => false,
    }
}

/// Whether the SMS currency is present and equals the transaction
/// currency.
fn currency_matches(parsed: &ParsedSms, tx: &Transaction) -> bool {
    parsed.currency == Some(tx.amount.currency)
}

/// Score how strongly `parsed` points at `tx`.
///
/// Points are additive, one award per independent signal:
///
/// | Signal                                            | Points |
/// |---------------------------------------------------|--------|
/// | Provider transaction id matches                   |    100 |
/// | Amount matches (minor units)                      |     50 |
/// | Sender number matches                             |     30 |
/// | Receiver number or gateway matches                |     20 |
///
/// The receiver/gateway award is given when the SMS gateway (when
/// known) names the transaction's gateway, compared
/// case-insensitively, or when the SMS receiver number (when known)
/// equals the transaction's customer phone number. The awards are
/// chosen so the thresholds in [`match_transaction`] line up with
/// the match rules: a transaction-id match alone (100), or amount
/// plus sender (50 + 30 = 80), reach the exact threshold, while an
/// amount match on its own (50) reaches only the probable
/// threshold.
pub fn score_candidate(parsed: &ParsedSms, tx: &Transaction) -> u32 {
    let mut score: u32 = 0;

    // Provider transaction id: the strongest possible signal.
    if both_present_and_equal(&parsed.trx_id, &tx.provider_trx_id) {
        score += 100;
    }

    if amount_matches(parsed, tx) {
        score += 50;
    }

    if both_present_and_equal(&parsed.sender_number, &tx.sender_number) {
        score += 30;
    }

    // Receiver / gateway: either signal earns the same award, once.
    let gateway_matches = parsed
        .gateway
        .is_some_and(|gateway| gateway.as_str().eq_ignore_ascii_case(tx.gateway.trim()));
    let receiver_matches = both_present_and_equal(&parsed.receiver_number, &tx.customer_phone);
    if gateway_matches || receiver_matches {
        score += 20;
    }

    score
}

/// Whether `id` names a concrete SMS payment channel — a wallet /
/// rail whose confirmation SMS the native parsers can attribute to
/// that channel. API-credential gateways (Stripe, PayPal, Razorpay)
/// and the channel-agnostic `Manual` gateway are not channels: an
/// SMS can never be "from" them, so they take no part in the
/// channel-binding guard below.
fn is_channel_gateway(id: GatewayId) -> bool {
    matches!(
        id,
        GatewayId::Bkash
            | GatewayId::Nagad
            | GatewayId::Rocket
            | GatewayId::Upay
            | GatewayId::Surecash
            | GatewayId::Cellfin
            | GatewayId::Tap
            | GatewayId::OkWallet
            | GatewayId::Ibbl
            | GatewayId::DbblBank
            | GatewayId::BracBank
            | GatewayId::Agrani
            | GatewayId::Upi
            | GatewayId::Paytm
            | GatewayId::Phonepe
            | GatewayId::Easypaisa
            | GatewayId::Jazzcash
    )
}

/// v0.0.4 channel-binding guard: the SMS's detected channel and the
/// transaction's gateway are both concrete channels (see
/// [`is_channel_gateway`]) and they differ. Such a candidate can
/// never be an *exact* match, however strong the other signals are:
/// with the checkout gateway picker (v0.0.4) the payer's chosen
/// gateway is a first-class fact, and a bKash confirmation must not
/// silently settle a payment the payer recorded as Nagad (the
/// wrong-channel settlement class fixed in Wave 8 for amounts).
/// The candidate may still be *probable* — reported for a human to
/// settle — because the money evidence (TrxID + amount + sender)
/// can be genuine even when the payer picked the wrong card.
/// Unknown on either side (unattributed SMS, plugin/manual/API
/// gateway) never triggers the guard.
fn channel_contradicted(parsed: &ParsedSms, tx: &Transaction) -> bool {
    let Some(sms_gateway) = parsed.gateway else {
        return false;
    };
    if !is_channel_gateway(sms_gateway) {
        return false;
    }
    match GatewayId::from_str(tx.gateway.trim()) {
        Some(tx_gateway) => is_channel_gateway(tx_gateway) && tx_gateway != sms_gateway,
        None => false,
    }
}

/// v0.0.7 envelope-sender identities per gateway (audit F-1): the
/// service sender names / header fragments the gateway's own alerts
/// arrive under, derived from the sender-id lists in
/// `patterns_bd::BD_SENDER_IDS` and `patterns_in_pk::IN_PK_SENDER_IDS`
/// plus the bank-header markers. Matched against the normalised
/// (lowercase, alphanumeric-only) envelope sender by substring.
fn expected_sender_markers(gateway: GatewayId) -> &'static [&'static str] {
    match gateway {
        GatewayId::Bkash => &["bkash", "16247"],
        GatewayId::Nagad => &["nagad", "16167"],
        GatewayId::Rocket => &["rocket", "dbbl", "16216"],
        GatewayId::Upay => &["upay"],
        GatewayId::Surecash => &["surecash", "mycash"],
        GatewayId::Cellfin => &["cellfin"],
        GatewayId::Tap => &["tap", "trustaxiata"],
        GatewayId::OkWallet => &["okwallet"],
        GatewayId::Ibbl => &["ibbl", "islamibank"],
        GatewayId::DbblBank => &["dbbl", "dutchbangla"],
        GatewayId::BracBank => &["bracbank", "brac"],
        GatewayId::Agrani => &["agrani"],
        GatewayId::Upi => &[
            "upi",
            "sbi",
            "hdfc",
            "icici",
            "axis",
            "kotak",
            "pnb",
            "baroda",
            "canara",
            "canbnk",
            "idbi",
            "yesbnk",
            "federal",
            "fedbnk",
            "iob",
            "centbk",
            "unionbank",
            "uboibk",
            "bobinb",
            "mahabk",
            "psbibk",
            "indianbank",
            "idfc",
            "rblbnk",
            "bandhan",
            "aubank",
            "paytm",
        ],
        GatewayId::Paytm => &["paytm"],
        GatewayId::Phonepe => &["phonepe"],
        GatewayId::Easypaisa => &["easypaisa"],
        GatewayId::Jazzcash => &["jazzcash"],
        _ => &[],
    }
}

/// v0.0.7 envelope guard (audit F-1 / B4a): when the SMS's detected
/// gateway has known service sender identities and the envelope
/// sender carries letters (a sender *name*, as opposed to a bare
/// number, which cannot be attributed either way), the envelope
/// must match one of those identities. A message whose body claims
/// bKash while its envelope says `RandomFraud` can be at most
/// probable — never an exact settlement — because sender-ID
/// spoofing is routine and amount + TrxID are not secrets.
fn envelope_contradicted(parsed: &ParsedSms) -> bool {
    let Some(gateway) = parsed.gateway else {
        return false;
    };
    let markers = expected_sender_markers(gateway);
    if markers.is_empty() {
        return false;
    }
    let raw = parsed.raw_sender.trim();
    if !raw.chars().any(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    let normalised: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    !markers.iter().any(|marker| normalised.contains(marker))
}

/// Normalise a phone number for comparison: digits only, with the
/// Bangladesh country code folded to the local trunk form.
fn normalise_phone(value: &str) -> String {
    let digits: String = value.chars().filter(|c| c.is_ascii_digit()).collect();
    if let Some(local) = digits.strip_prefix("880") {
        format!("0{local}")
    } else {
        digits
    }
}

/// v0.0.7 recorded-payer guard (audit F-1 / B4b): when the
/// transaction carries a recorded payer number — the checkout
/// submit's `sender_number`, or the `customer_phone` given at
/// creation — and the SMS carries a parsed sender number, a
/// mismatch blocks exact settlement. The candidate may still be
/// probable for a human to settle.
fn sender_contradicted(parsed: &ParsedSms, tx: &Transaction) -> bool {
    let Some(sms_sender) = parsed.sender_number.as_deref() else {
        return false;
    };
    let recorded = tx.sender_number.as_deref().or(tx.customer_phone.as_deref());
    match recorded {
        Some(recorded) if !recorded.trim().is_empty() => {
            normalise_phone(recorded) != normalise_phone(sms_sender)
        }
        _ => false,
    }
}

/// Match `parsed` against `pending`, honouring `already_used_trx`
/// (the provider transaction ids already consumed by earlier SMS
/// verifications).
///
/// Rules, in order:
///
/// 1. If the SMS carries a transaction id that is in
///    `already_used_trx`, the result is
///    [`MatchOutcome::Duplicate`], regardless of the candidates.
/// 2. Candidates are the transactions in `pending` whose status is
///    [`TxStatus::Pending`] or [`TxStatus::Processing`].
/// 3. A candidate is *exact* when its score (see
///    [`score_candidate`]) is at least 80 — in practice a matching
///    provider transaction id, or a matching amount together with a
///    matching sender number — and neither the Wave 8 amount guard
///    nor the v0.0.4 channel guard contradicts it: when the SMS's
///    detected channel and the transaction's gateway are two
///    different concrete channels (e.g. a bKash SMS against a Nagad
///    transaction), the candidate is at most probable, never exact.
///    If several candidates are exact, the oldest one by
///    `created_at` wins, so a repeated payment settles the
///    longest-waiting transaction first.
/// 4. Otherwise a candidate is *probable* when its score is at
///    least 50 and both its amount and its currency match the SMS
///    (the sender differing or being absent is exactly what keeps
///    it probable rather than exact). The highest-scoring probable
///    candidate wins; ties break towards the oldest `created_at`.
/// 5. Otherwise the result is [`MatchOutcome::NoMatch`].
pub fn match_transaction(
    parsed: &ParsedSms,
    pending: &[Transaction],
    already_used_trx: &HashSet<String>,
) -> MatchOutcome {
    // 1. Replay guard: a transaction id may verify one payment only.
    if let Some(trx_id) = parsed.trx_id.as_deref().map(str::trim) {
        if !trx_id.is_empty() && already_used_trx.contains(trx_id) {
            return MatchOutcome::Duplicate;
        }
    }

    let candidates: Vec<&Transaction> = pending.iter().filter(|tx| is_candidate(tx)).collect();

    // 3. Exact matches: highest confidence, oldest first.
    //
    // Wave 8 guard: a candidate whose amount *contradicts* an amount
    // present in the SMS can never be exact, however strong the other
    // signals are. Before this guard, a matching provider TrxID alone
    // (100 points) settled a transaction for a different amount —
    // a Tk 999 payment verified against a Tk 1,250 SMS. A missing SMS
    // amount does not block exactness; a conflicting one does.
    let amount_contradicted =
        |tx: &Transaction| parsed.amount_minor.is_some() && !amount_matches(parsed, tx);
    let mut exact: Vec<&Transaction> = candidates
        .iter()
        .copied()
        .filter(|tx| {
            score_candidate(parsed, tx) >= EXACT_THRESHOLD
                && !amount_contradicted(tx)
                && !channel_contradicted(parsed, tx)
                && !envelope_contradicted(parsed)
                && !sender_contradicted(parsed, tx)
        })
        .collect();
    exact.sort_by_key(|tx| tx.created_at);
    if let Some(tx) = exact.first() {
        return MatchOutcome::Exact(tx.id.clone());
    }

    // 4. Probable matches: amount and currency must both be
    // confirmed; the sender is what is missing or different.
    let mut probable: Vec<(u32, &Transaction)> = candidates
        .iter()
        .copied()
        .filter(|tx| amount_matches(parsed, tx) && currency_matches(parsed, tx))
        .map(|tx| (score_candidate(parsed, tx), tx))
        .filter(|(score, _)| *score >= PROBABLE_THRESHOLD)
        .collect();
    // Highest score first, oldest first within the same score.
    probable.sort_by(|(score_a, a), (score_b, b)| {
        score_b
            .cmp(score_a)
            .then_with(|| a.created_at.cmp(&b.created_at))
    });
    if let Some((_, tx)) = probable.first() {
        return MatchOutcome::Probable(tx.id.clone());
    }

    MatchOutcome::NoMatch
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use miraclepay_domain::money::{Currency, Money};
    use miraclepay_gateways::types::GatewayId;

    const SENDER: &str = "01711000000";
    const OTHER_SENDER: &str = "01822000000";
    const RECEIVER: &str = "01933000000";

    fn at(hour: u32) -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 11, 26, hour, 0, 0).unwrap()
    }

    fn tx(id: &str, amount_minor: i64, created_hour: u32) -> Transaction {
        Transaction {
            id: id.to_string(),
            merchant_id: "merchant-1".to_string(),
            gateway: "bkash".to_string(),
            amount: Money::new(amount_minor, Currency::BDT),
            status: TxStatus::Pending,
            customer_name: None,
            customer_email: None,
            customer_phone: Some(RECEIVER.to_string()),
            provider_trx_id: None,
            sender_number: Some(SENDER.to_string()),
            reference: None,
            metadata: serde_json::Value::Null,
            base_amount_minor: 0,
            fee_minor: 0,
            discount_minor: 0,
            total_minor: 0,
            return_url: None,
            cancel_url: None,
            webhook_url: None,
            proof_files: Vec::new(),
            proof_submitted_at: None,
            created_at: at(created_hour),
            updated_at: at(created_hour),
        }
    }

    fn sms() -> ParsedSms {
        ParsedSms {
            gateway: Some(GatewayId::Bkash),
            sender_number: Some(SENDER.to_string()),
            receiver_number: Some(RECEIVER.to_string()),
            amount_minor: Some(150_000),
            currency: Some(Currency::BDT),
            trx_id: Some("TRX-ABC123".to_string()),
            reference: None,
            balance_minor: None,
            raw_sender: "bKash".to_string(),
            raw_body: "You have received Tk 1,500.00 from 01711000000. TrxID TRX-ABC123"
                .to_string(),
            received_at: at(10),
        }
    }

    fn no_used() -> HashSet<String> {
        HashSet::new()
    }

    #[test]
    fn trx_id_match_with_contradicting_amount_is_not_exact() {
        // Wave 8: this test previously asserted the unsafe behaviour
        // (TrxID match settled a different-amount transaction). The
        // score is still 100 — scoring is unchanged — but
        // match_transaction must refuse Exact when the SMS amount
        // contradicts the transaction amount.
        let mut candidate = tx("tx-1", 999_999, 9);
        candidate.provider_trx_id = Some("TRX-ABC123".to_string());
        candidate.sender_number = Some(OTHER_SENDER.to_string());
        let mut parsed = sms();
        parsed.amount_minor = Some(1);
        parsed.receiver_number = None;
        parsed.gateway = None;

        assert_eq!(score_candidate(&parsed, &candidate), 100);
        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::NoMatch
        );
    }

    #[test]
    fn spoofed_envelope_sender_is_never_exact() {
        // v0.0.7 regression (audit B4a): amount + TrxID match, but
        // the envelope sender is not a bKash service identity.
        let mut candidate = tx("tx-spoof-1", 150_000, 9);
        candidate.provider_trx_id = Some("TRX-ABC123".to_string());
        let mut parsed = sms();
        parsed.raw_sender = "RandomFraud".to_string();
        assert_ne!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::Exact("tx-spoof-1".to_string())
        );
    }

    #[test]
    fn recorded_payer_mismatch_is_never_exact() {
        // v0.0.7 regression (audit B4b): legit bKash envelope and
        // matching amount + TrxID, but the SMS payer number differs
        // from the payer number recorded on the transaction.
        let mut candidate = tx("tx-spoof-2", 150_000, 9);
        candidate.provider_trx_id = Some("TRX-ABC123".to_string());
        let mut parsed = sms();
        parsed.sender_number = Some(OTHER_SENDER.to_string());
        parsed.receiver_number = None;
        assert_ne!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::Exact("tx-spoof-2".to_string())
        );
    }

    #[test]
    fn legit_envelope_and_recorded_payer_still_exact() {
        // The standard flow must keep settling: real gateway
        // envelope, recorded payer == SMS payer, amount + TrxID.
        let mut candidate = tx("tx-ok-1", 150_000, 9);
        candidate.provider_trx_id = Some("TRX-ABC123".to_string());
        let parsed = sms();
        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::Exact("tx-ok-1".to_string())
        );
    }

    #[test]
    fn cross_channel_sms_is_probable_never_exact() {
        // v0.0.4 channel binding: every money signal matches (TrxID,
        // amount, sender, receiver) but the SMS is a bKash
        // confirmation and the transaction's gateway is Nagad.
        // Scoring is unchanged (200); the outcome must be Probable —
        // reported for a human — never an automatic Exact settle.
        let mut candidate = tx("tx-cc-1", 150_000, 9);
        candidate.gateway = "nagad".to_string();
        candidate.provider_trx_id = Some("TRX-ABC123".to_string());
        let parsed = sms();

        assert_eq!(score_candidate(&parsed, &candidate), 200);
        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::Probable("tx-cc-1".to_string())
        );
    }

    #[test]
    fn same_channel_sms_still_exact() {
        let mut candidate = tx("tx-cc-2", 150_000, 9);
        candidate.provider_trx_id = Some("TRX-ABC123".to_string());
        let parsed = sms();

        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::Exact("tx-cc-2".to_string())
        );
    }

    #[test]
    fn channel_guard_ignores_unattributed_sms() {
        // A plugin-parsed SMS carries no channel; the guard must not
        // fire and the TrxID match settles as before.
        let mut candidate = tx("tx-cc-3", 150_000, 9);
        candidate.gateway = "nagad".to_string();
        candidate.provider_trx_id = Some("TRX-ABC123".to_string());
        let mut parsed = sms();
        parsed.gateway = None;

        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::Exact("tx-cc-3".to_string())
        );
    }

    #[test]
    fn channel_guard_ignores_non_channel_tx_gateway() {
        // `manual` is channel-agnostic: a bKash SMS may settle a
        // manual transaction on the strength of the other signals.
        let mut candidate = tx("tx-cc-4", 150_000, 9);
        candidate.gateway = "manual".to_string();
        candidate.provider_trx_id = Some("TRX-ABC123".to_string());
        let parsed = sms();

        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::Exact("tx-cc-4".to_string())
        );
    }

    #[test]
    fn exact_by_amount_and_sender_without_trx_id() {
        let candidate = tx("tx-2", 150_000, 9);
        let mut parsed = sms();
        parsed.trx_id = None;
        parsed.receiver_number = None;
        parsed.gateway = None;

        // 50 (amount) + 30 (sender) = 80, exactly the threshold.
        assert_eq!(score_candidate(&parsed, &candidate), 80);
        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::Exact("tx-2".to_string())
        );
    }

    #[test]
    fn probable_by_amount_and_currency_only() {
        let candidate = tx("tx-3", 150_000, 9);
        let mut parsed = sms();
        parsed.trx_id = None;
        parsed.sender_number = Some(OTHER_SENDER.to_string());
        parsed.receiver_number = None;
        parsed.gateway = None;

        // Amount matches, currency matches, sender differs.
        assert_eq!(score_candidate(&parsed, &candidate), 50);
        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::Probable("tx-3".to_string())
        );
    }

    #[test]
    fn probable_when_sender_is_absent() {
        let candidate = tx("tx-4", 150_000, 9);
        let mut parsed = sms();
        parsed.trx_id = None;
        parsed.sender_number = None;
        parsed.receiver_number = None;
        parsed.gateway = None;

        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::Probable("tx-4".to_string())
        );
    }

    #[test]
    fn duplicate_when_trx_id_already_used() {
        let mut candidate = tx("tx-5", 150_000, 9);
        candidate.provider_trx_id = Some("TRX-ABC123".to_string());
        let parsed = sms();
        let mut used = HashSet::new();
        used.insert("TRX-ABC123".to_string());

        assert_eq!(
            match_transaction(&parsed, &[candidate], &used),
            MatchOutcome::Duplicate
        );
    }

    #[test]
    fn duplicate_is_checked_even_with_no_candidates() {
        let parsed = sms();
        let mut used = HashSet::new();
        used.insert("TRX-ABC123".to_string());

        assert_eq!(
            match_transaction(&parsed, &[], &used),
            MatchOutcome::Duplicate
        );
    }

    #[test]
    fn no_match_when_nothing_is_pending() {
        let parsed = sms();
        assert_eq!(
            match_transaction(&parsed, &[], &no_used()),
            MatchOutcome::NoMatch
        );
    }

    #[test]
    fn no_match_for_wrong_amount() {
        let candidate = tx("tx-6", 140_000, 9);
        let mut parsed = sms();
        parsed.trx_id = None;

        // Sender matches (30) and gateway matches (20), but without
        // the amount neither threshold that matters is reachable.
        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::NoMatch
        );
    }

    #[test]
    fn no_match_when_amount_is_missing_from_sms() {
        let candidate = tx("tx-7", 150_000, 9);
        let mut parsed = sms();
        parsed.trx_id = None;
        parsed.amount_minor = None;

        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::NoMatch
        );
    }

    #[test]
    fn amount_match_in_wrong_currency_is_not_probable() {
        let candidate = tx("tx-8", 150_000, 9);
        let mut parsed = sms();
        parsed.trx_id = None;
        parsed.sender_number = Some(OTHER_SENDER.to_string());
        parsed.currency = Some(Currency::INR);
        parsed.receiver_number = None;
        parsed.gateway = None;

        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::NoMatch
        );
    }

    #[test]
    fn completed_transactions_are_not_candidates() {
        let mut candidate = tx("tx-9", 150_000, 9);
        candidate.status = TxStatus::Completed;
        candidate.provider_trx_id = Some("TRX-ABC123".to_string());
        let parsed = sms();

        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::NoMatch
        );
    }

    #[test]
    fn processing_transactions_are_candidates() {
        let mut candidate = tx("tx-10", 150_000, 9);
        candidate.status = TxStatus::Processing;
        let mut parsed = sms();
        parsed.trx_id = None;
        parsed.receiver_number = None;
        parsed.gateway = None;

        assert_eq!(
            match_transaction(&parsed, &[candidate], &no_used()),
            MatchOutcome::Exact("tx-10".to_string())
        );
    }

    #[test]
    fn oldest_exact_candidate_wins() {
        let newer = tx("tx-new", 150_000, 12);
        let older = tx("tx-old", 150_000, 8);
        let mut parsed = sms();
        parsed.trx_id = None;
        parsed.receiver_number = None;
        parsed.gateway = None;

        assert_eq!(
            match_transaction(&parsed, &[newer, older], &no_used()),
            MatchOutcome::Exact("tx-old".to_string())
        );
    }

    #[test]
    fn score_candidate_awards_each_signal_once() {
        let mut candidate = tx("tx-11", 150_000, 9);
        candidate.provider_trx_id = Some("TRX-ABC123".to_string());
        let parsed = sms();

        // 100 (trx) + 50 (amount) + 30 (sender) + 20 (gateway/receiver).
        assert_eq!(score_candidate(&parsed, &candidate), 200);

        let unrelated = tx("tx-12", 1, 9);
        let mut parsed = sms();
        parsed.trx_id = Some("TRX-OTHER".to_string());
        parsed.sender_number = Some(OTHER_SENDER.to_string());
        parsed.receiver_number = None;
        parsed.gateway = Some(GatewayId::Nagad);
        assert_eq!(score_candidate(&parsed, &unrelated), 0);
    }
}
