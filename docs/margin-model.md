# Margin model

## Current coverage

Portfolio analytics reports exposure and, when scope matching succeeds, account equity and effective leverage. The simulator accepts explicitly verified positive equity from its caller. It does not calculate exchange maintenance margin or a new liquidation price.

Cross, unified, portfolio, and isolated scopes have different collateral boundaries. [Portfolio analytics](portfolio-analytics.md) describes the conservative joins. Isolated scope and ambiguous account values remain unavailable.

## Supported calculation boundaries

A future margin calculation needs the historical tier schedule, position notional, collateral value, and the applicable scope. For a supported tier, maintenance margin can be expressed as notional multiplied by the maintenance margin rate, with any tier offsets required by the venue. A cross scope must aggregate the applicable positions and collateral before evaluating its buffer.

Do not substitute today's margin tiers for historical tiers. Unified and portfolio margin can include collateral and offsets absent from the source. An isolated estimate requires the position's actual isolated collateral allocation.

See [liquidation proximity](liquidation-proximity.md) for the snapshot threshold comparison available today.
