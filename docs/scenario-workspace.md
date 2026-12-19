# Scenario workspace and comparison

Open `/stress-test` to edit shock rules and preview a scenario. The initial portfolio is a hypothetical example. To use a historical account, enter a snapshot date, search for the wallet, and load its complete position set. The snapshot must already be downloaded through the dashboard or API. Reference prices are inferred from source notional and size. Accounts with missing reference prices or more than 5,000 positions cannot be loaded into the simulator.

Select a preset to edit its rules. Market rules take precedence over venue, category, and global rules. Categories come from `config/market-categories.json`. The preview runs after a short pause and retains the previous result with a pending indicator during recalculation. Save as new to create a scenario or update an existing custom scenario.

Equity is available only when collateral scope is verified. A manually checked scope is a caller assertion. The size multiplier scales positions at fixed equity. An optional target gross leverage instead scales positions to the requested multiple of verified equity. The optional margin rate estimates coverage from stressed gross exposure and equity. It is a hypothetical rate, without exchange margin rules. Reported liquidation thresholds stay fixed and crossings do not imply execution.

The impact panel shows equity, incremental P&L, gross exposure, cumulative market contributions, baseline exposure allocation, and market stress. The risk panel shows position contributors, threshold crossings, margin coverage, unresolved scopes, and a position inspector.

Open `/compare` to compare up to six saved scenarios on the same portfolio. Select a baseline for P&L differences and inspect the diverging bars and market heatmap. The current portfolio is retained in the browser session when moving between these pages.

## Preview API

`POST /api/v1/workspace/preview` accepts a scenario from the scenario library, positions in the simulation format, optional `account_equity`, and `collateral_scope_verified`. It returns the simulation results and each market's resolved shock and source. The endpoint accepts up to 100 rules and 5,000 positions.
