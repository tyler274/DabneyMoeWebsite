//! Command-line interface for investment account portfolio analysis and trades.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use portfolio_core::{
    analyze_buy, analyze_rebalance, analyze_sell, load_portfolio, AccountType, PortfolioImpact,
    TaxWithholding, TradeSide,
};
use serde::Serialize;

#[derive(Parser, Debug)]
#[command(
    name = "portfolio-cli",
    version,
    about = "Analyze Raymond James portfolio CSV exports and plan buy, sell, or rebalance trades."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
enum AccountArg {
    Taxable,
    Traditional,
    Roth,
}

impl From<AccountArg> for AccountType {
    fn from(value: AccountArg) -> Self {
        match value {
            AccountArg::Taxable => AccountType::Taxable,
            AccountArg::Traditional => AccountType::TraditionalIra,
            AccountArg::Roth => AccountType::RothIra,
        }
    }
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Summarize holdings, cash, and total portfolio value.
    Analyze {
        #[arg(long)]
        csv: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Compute whole-share buys for a cash deposit.
    Buy {
        #[arg(long)]
        csv: PathBuf,
        #[arg(long)]
        amount: f64,
        #[arg(long)]
        json: bool,
    },
    /// Compute whole-share sells for a withdrawal or net distribution.
    Sell {
        #[arg(long)]
        csv: PathBuf,
        #[arg(long)]
        amount: f64,
        #[arg(long, value_enum, default_value_t = AccountArg::Traditional)]
        account: AccountArg,
        #[arg(long)]
        no_withholding: bool,
        #[arg(long, default_value_t = 20.0)]
        federal_pct: f64,
        #[arg(long, default_value_t = 7.0)]
        state_pct: f64,
        #[arg(long)]
        json: bool,
    },
    /// Rebalance current holdings toward a target portfolio CSV.
    Rebalance {
        #[arg(long)]
        csv: PathBuf,
        #[arg(long)]
        target_csv: PathBuf,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Serialize)]
struct AnalyzeOutput {
    total_portfolio: f64,
    total_fund_value: f64,
    cash_value: f64,
    holdings_count: usize,
    holdings: Vec<portfolio_core::Holding>,
}

#[derive(Serialize)]
struct ReportOutput<T: Serialize> {
    report: T,
    impact: PortfolioImpact,
}

fn read_file(path: &PathBuf) -> Result<String, String> {
    fs::read_to_string(path).map_err(|err| format!("Failed to read {}: {err}", path.display()))
}

fn run(cli: Cli) -> Result<String, String> {
    match cli.command {
        Command::Analyze { csv, json } => {
            let text = read_file(&csv)?;
            let (holdings, cash_value) = load_portfolio(&text)?;
            let total_fund_value: f64 = holdings.iter().map(|h| h.current_value).sum();
            let total_portfolio = total_fund_value + cash_value;
            let output = AnalyzeOutput {
                total_portfolio,
                total_fund_value,
                cash_value,
                holdings_count: holdings.len(),
                holdings,
            };
            if json {
                serde_json::to_string_pretty(&output).map_err(|err| err.to_string())
            } else {
                Ok(format!(
                    "Holdings: {}\nFunds: ${total_fund_value:.2}\nCash: ${cash_value:.2}\nTotal: ${total_portfolio:.2}",
                    output.holdings_count
                ))
            }
        }
        Command::Buy { csv, amount, json } => {
            let text = read_file(&csv)?;
            let report = analyze_buy(&text, amount)?;
            let impact = PortfolioImpact::from_buy(&report);
            if json {
                serde_json::to_string_pretty(&ReportOutput { report, impact })
                    .map_err(|err| err.to_string())
            } else {
                let mut lines = vec![format!(
                    "Buy deposit: ${:.2} (total cost: ${:.2}, leftover: ${:.2})",
                    report.deposit,
                    report.total_cost(),
                    report.leftover()
                )];
                for line in &report.plan {
                    if line.shares_to_buy > 0 {
                        lines.push(format!(
                            "BUY {} {} (~${:.2})",
                            line.shares_to_buy, line.holding.symbol, line.cost
                        ));
                    }
                }
                Ok(lines.join("\n"))
            }
        }
        Command::Sell {
            csv,
            amount,
            account,
            no_withholding,
            federal_pct,
            state_pct,
            json,
        } => {
            let text = read_file(&csv)?;
            let acct: AccountType = account.into();
            let (net_withdrawal, withholding) = if acct.is_ira() && !no_withholding {
                let rates = TaxWithholding {
                    federal_pct,
                    state_pct,
                };
                if rates.total_pct() >= 100.0 {
                    return Err(
                        "Combined federal and state withholding must be less than 100%.".into(),
                    );
                }
                (Some(amount), Some(rates))
            } else {
                (None, None)
            };
            let report = analyze_sell(&text, acct, amount, net_withdrawal, withholding)?;
            let impact = PortfolioImpact::from_sell(&report);
            if json {
                serde_json::to_string_pretty(&ReportOutput { report, impact })
                    .map_err(|err| err.to_string())
            } else {
                let mut lines = vec![format!(
                    "Sell distribution: ${:.2} (proceeds: ${:.2}, shortfall: ${:.2})",
                    report.withdrawal,
                    report.total_proceeds(),
                    report.shortfall()
                )];
                for line in &report.plan {
                    if line.shares_to_sell > 0 {
                        lines.push(format!(
                            "SELL {} {} (~${:.2})",
                            line.shares_to_sell, line.holding.symbol, line.proceeds
                        ));
                    }
                }
                Ok(lines.join("\n"))
            }
        }
        Command::Rebalance {
            csv,
            target_csv,
            json,
        } => {
            let text = read_file(&csv)?;
            let target_text = read_file(&target_csv)?;
            let report = analyze_rebalance(&text, &target_text)?;
            let impact = PortfolioImpact::from_rebalance(&report);
            if json {
                serde_json::to_string_pretty(&ReportOutput { report, impact })
                    .map_err(|err| err.to_string())
            } else {
                let mut lines = vec![format!(
                    "Rebalance total: ${:.2} (buys: ${:.2}, cash leftover: ${:.2})",
                    report.total_portfolio(),
                    report.total_buys(),
                    report.cash_leftover()
                )];
                for line in &report.plan {
                    let verb = match line.side {
                        TradeSide::Buy => "BUY",
                        TradeSide::Sell => "SELL",
                        TradeSide::Hold => "HOLD",
                    };
                    lines.push(format!(
                        "{verb} {} {} (~${:.2})",
                        line.shares, line.holding.symbol, line.amount
                    ));
                }
                Ok(lines.join("\n"))
            }
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(output) => {
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    const SAMPLE_CSV: &str = "\
Description,SYMBOL/CUSIP,Quantity,Delayed Price,Current Value,Product Type
FUND ALPHA,ALP,100,$10.00,$1000.00,Funds
FUND BETA,BET,50,$20.00,$1000.00,Funds
Raymond James Bank Deposit Program,,200,$1.00,$200.00,Cash & Cash Alternatives
";

    fn write_temp_csv(tag: &str, body: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!("portfolio_cli_{tag}_{nanos}.csv"));
        fs::write(&path, body).unwrap();
        path
    }

    #[test]
    fn analyze_and_buy_json_work() {
        let path = write_temp_csv("analyze", SAMPLE_CSV);
        let out = run(Cli::parse_from([
            "portfolio-cli",
            "analyze",
            "--csv",
            path.to_str().unwrap(),
            "--json",
        ]))
        .unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(parsed["holdings_count"], 2);
        assert_eq!(parsed["total_portfolio"], 2200.0);

        let buy_out = run(Cli::parse_from([
            "portfolio-cli",
            "buy",
            "--csv",
            path.to_str().unwrap(),
            "--amount",
            "100",
            "--json",
        ]))
        .unwrap();
        let buy_json: serde_json::Value = serde_json::from_str(&buy_out).unwrap();
        assert_eq!(buy_json["report"]["deposit"], 100.0);

        let sell_err = run(Cli::parse_from([
            "portfolio-cli",
            "sell",
            "--csv",
            path.to_str().unwrap(),
            "--amount",
            "100",
            "--federal-pct",
            "60",
            "--state-pct",
            "50",
        ]));
        assert!(sell_err.is_err());

        let _ = fs::remove_file(path);
    }
}
