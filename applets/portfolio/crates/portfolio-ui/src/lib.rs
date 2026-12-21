//! Leptos UI components for the investment account portfolio applet.
//!
//! Designed as a standalone crate with zero circular dependency back to
//! `crates/ui` or `crates/ui-core`.

pub mod calculator;
pub mod chart;

pub use calculator::{InvestmentAccountCalculator, IraSellCalculator, PortfolioCalculator};
pub use chart::PortfolioImpactCharts;

#[cfg(all(test, feature = "ssr"))]
mod tests {
    use super::*;
    use leptos::prelude::*;

    #[test]
    fn portfolio_calculator_renders_ssr() {
        let html = view! { <PortfolioCalculator /> }.to_html();
        assert!(html.contains("Sell / Withdraw"));
        assert!(html.contains("Buy / Deposit"));
        assert!(html.contains("Rebalance"));
    }
}
