use thiserror::Error;

/// Typed rule and data errors of the core.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum RuleError {
    #[error("data parse error: {0}")]
    Parse(String),
    #[error("invalid data: {0}")]
    InvalidData(String),
    #[error("AP value {0} is not a non-negative multiple of 0.5")]
    InvalidAp(f64),
    #[error("unknown unit class `{0}`")]
    UnknownUnitClass(String),
    #[error("unknown terrain `{0}`")]
    UnknownTerrain(String),
    #[error("tech level {level} of branch {branch} is outside 1..=3")]
    InvalidTechLevel { branch: String, level: u8 },
    #[error("unit class `{0}` has no ground defense and cannot be attacked by ground units")]
    NoGroundDefense(String),
    #[error("hexes {0:?} and {1:?} are not adjacent")]
    NotAdjacent(crate::hex::Hex, crate::hex::Hex),
    #[error("not supported yet: {0}")]
    Unsupported(String),
    #[error("unknown unit {0}")]
    UnknownUnit(u32),
    #[error("unit {0} does not belong to the active side")]
    NotYourUnit(u32),
    #[error("illegal move of unit {unit}: {reason:?}")]
    IllegalMove { unit: u32, reason: MoveError },
    #[error("illegal attack by unit {unit}: {reason:?}")]
    IllegalAttack { unit: u32, reason: AttackError },
    #[error("unit {0} has no pending advance")]
    NoPendingAdvance(u32),
    #[error("illegal economy action: {0:?}")]
    IllegalEconomy(EconomyError),
    #[error("illegal strategic transfer of unit {unit}: {reason:?}")]
    IllegalTransfer { unit: u32, reason: TransferError },
    #[error("unit {unit} cannot be pinned to {hq}")]
    IllegalPin { unit: u32, hq: u32 },
    #[error("the game is over")]
    GameOver,
    #[error("unit {0} is in a combat waiting for its result")]
    UnitInCombat(u32),
    #[error("combats waiting for a result: resolve them before ending the phase")]
    CombatsPending,
    #[error("no pending combat {0}")]
    UnknownCombat(u32),
    #[error("illegal fortification by unit {unit}: {reason:?}")]
    IllegalFortify { unit: u32, reason: FortifyError },
    #[error("illegal bridge action by unit {unit}: {reason:?}")]
    IllegalBridge { unit: u32, reason: BridgeError },
    #[error("illegal air action by unit {unit}: {reason:?}")]
    IllegalAir {
        unit: u32,
        reason: crate::game::AirError,
    },
    #[error("illegal helicopter transfer by unit {unit}: {reason:?}")]
    IllegalHeli {
        unit: u32,
        reason: crate::game::HeliError,
    },
    #[error("illegal decision `{id}`: {reason:?}")]
    IllegalDecision {
        id: String,
        reason: crate::game::DecisionError,
    },
}

/// Why field fortification is refused (R-ENG-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FortifyError {
    Disabled,
    ClassCannotFortify,
    Acted,
    NotOwnHex,
    Impassable,
    AlreadyFortified,
    EnemyZoc,
}

/// Why building or bombarding a bridge is rejected (R-MOVE-02).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeError {
    NotEngineer,
    /// Engineers build only in a phase they have not acted in.
    Acted,
    NoCanal,
    AlreadyBridged,
    /// Needs a friendly ground unit on the far bank.
    NoFriendlyOnFarBank,
    /// R-MOVE-02 roller bridge: the far bank must be controlled by the builder.
    NoFriendlyFoothold,
    NoBridge,
}

/// Why a strategic transfer is rejected (R-MOVE-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferError {
    Acted,
    RollerBridge,
    StartsInZoc,
    /// No road route through own hexes outside enemy ZOC to a free destination.
    NoRoute,
    NotEnoughMpp,
    /// R-ECO-02 variant `reinforce_locks`: reinforced this phase.
    Reinforced,
    /// R-MOVE-05 variant `transfer_supply_min`: unit supply too low.
    LowSupply,
}

/// Why a reinforcement or purchase is rejected (R-ECO-02, R-ECO-03, R-SUP-03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EconomyError {
    ZeroSteps,
    /// The unit already moved, attacked or fired this phase.
    UnitActed,
    /// Supply below every reinforcement band.
    NoSupply,
    /// Over the band's steps per phase.
    StepLimit,
    FullStrength,
    /// R-ECO-02 variant `reinforce_supply_cap`: over the band's strength cap.
    SupplyCap,
    NotEnoughMpp,
    /// Scenario force limit for this class reached (destroyed units count).
    PurchaseLimit,
    /// R-TECH-02.
    UnknownBoost,
    NotYourBoost,
    BoostAlreadyBought,
    /// The branch would go more than one level above its scenario start.
    BoostCap,
    /// R-ECO-02 variant `reinforce_locks`: no elite steps next to an enemy unit.
    EliteNearEnemy,
    /// R-ECO-02 variant `arrival_choice`: not an own source of value ≥ 8 free of
    /// adjacent enemies, or the variant is off.
    BadArrival,
}

/// Why a move is rejected (R-MOVE-01..04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveError {
    EmptyPath,
    /// Entered enemy ZOC this phase, attacked without exploitation, or no AP.
    CannotMove,
    NotAdjacent,
    Impassable,
    RoadRequired,
    Occupied,
    /// Path continues after entering enemy ZOC.
    ZocStop,
    /// Direct step from one enemy ZOC hex to another.
    ZocToZoc,
    /// R-MOVE-02: a boat crossing must be the last step.
    BoatCrossingNotLast,
    NotEnoughAp,
    /// R-MOVE-06 (stage 4b): a closed border, or a unit of a nation in ceasefire.
    ClosedBorder,
}

/// Why an attack or bombardment is rejected (R-MOVE-04, R-COMBAT-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackError {
    NoStrikes,
    NoAp,
    NotAdjacent,
    OutOfRange,
    NotEnemy,
    NotGroundTarget,
    /// Artillery attacks only by bombardment.
    UseBombard,
    CannotBombard,
    /// R-EVT-01 (stage 4b): the unit or its target belongs to a nation in ceasefire.
    Ceasefire,
    /// R-MOVE-06 (stage 4b): a closed border between the unit and its target.
    ClosedBorder,
}
