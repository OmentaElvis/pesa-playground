mod common;

use crate::{define_tests, self_test::runner::TestStep};

use common::*;

pub mod b2b;
pub mod b2b_express_checkout;
pub mod b2b_status_balance;
pub mod b2c;
pub mod balance_query;
pub mod c2b;
pub mod c2b_simulation;
pub mod create_project;
pub mod dynamic_qr;
pub mod reversal;
pub mod send_money;
pub mod stkpush;
pub mod stkpush_query;
pub mod system_purge;
pub mod tax_remittance;
pub mod transaction_status_query;

define_tests!(
    InitProject {
        name: "init_project",
        description: "Prepares a test project for the next sequence of tests",
        ctor: create_project::InitProjectTest
    },
    SendMoney {
        name: "send_money",
        description: "Validates user-to-user (P2P) transfers, covering successful transactions, insufficient funds, and invalid account scenarios.",
        ctor: send_money::SendMoneyTest
    },
    Stkpush {
        name: "stkpush",
        description: "Performs stkpush",
        ctor: stkpush::StkpushTest
    },
    StkPushQuery {
        name: "stkpush_query",
        description: "Checks STK Push Query status for pending, completed, cancelled, and invalid requests",
        ctor: stkpush_query::StkPushQueryTest
    },
    C2B {
        name: "c2b",
        description: "Performs C2B tests",
        ctor: c2b::C2BTest
    },
    C2bSimulation {
        name: "c2b_simulation",
        description: "Performs C2B payment simulation API tests",
        ctor: c2b_simulation::C2bSimulationTest
    },
    B2B {
        name: "b2b",
        description: "Performs B2B payment request tests for Pay Bill, Buy Goods, and Top Up",
        ctor: b2b::B2BTest
    },
    B2BStatusBalance {
        name: "b2b_status_balance",
        description: "Verifies Transaction Status and Balance Query behavior for B2B transactions",
        ctor: b2b_status_balance::B2BStatusBalanceTest
    },
    B2bExpressCheckout {
        name: "b2b_express_checkout",
        description: "Performs B2B Express Checkout tests and verifies prompt outcomes and ledger updates",
        ctor: b2b_express_checkout::B2bExpressCheckoutTest
    },
    B2C {
        name: "b2c",
        description: "Performs B2C tests",
        ctor: b2c::B2CTest
    },
    BalanceQuery {
        name: "balance_query",
        description: "Performs Balance Query tests",
        ctor: balance_query::BalanceQueryTest
    },
    TransactionStatusQuery {
        name: "transaction_status_query",
        description: "Performs Transaction Status Query tests",
        ctor: transaction_status_query::TransactionStatusQueryTest
    },
    DynamicQr {
        name: "dynamic_qr",
        description: "Generates and validates Dynamic QR codes",
        ctor: dynamic_qr::DynamicQrTest
    },
    Reversal {
        name: "reversal",
        description: "Reverses a legitimate C2B Paybill transaction via the Reversal API, including error cases",
        ctor: reversal::ReversalTest
    },
    TaxRemittance {
        name: "tax_remittance",
        description: "Performs Tax Remittance tests and verifies generated KRA business protections",
        ctor: tax_remittance::TaxRemittanceTest
    },
    SystemPurge {
        name: "system_purge",
        description: "Verifies system data purge functionality resets the database to a clean state",
        ctor: system_purge::SystemPurgeTest
    },
);
