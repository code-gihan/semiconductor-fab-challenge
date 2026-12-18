// True-size pieces of the challenge's interface, used as the pictures of a software product.
// The lots, tools and vehicles in them are sample data that show what each decision looks like.
import styles from './fragments.module.css'

const cx = (...names: Array<string | false>) => names.filter(Boolean).join(' ')

/** Equipment dispatching: the queue in front of a free tool, with the lot the rule picked. */
export function LotQueue() {
  const lots = [
    { id: 'L-2041', product: 'Product 3', step: 'Litho 47', waited: '2 h 05', picked: true },
    { id: 'L-1987', product: 'Product 1', step: 'Litho 12', waited: '1 h 40', picked: false },
    { id: 'L-2102', product: 'Product 3', step: 'Litho 47', waited: '0 h 55', picked: false },
    { id: 'L-2015', product: 'Product 2', step: 'Litho 30', waited: '0 h 20', picked: false },
  ]
  return (
    <div className={styles.ui} data-ui aria-hidden="true">
      <div className={styles.bar}>
        <span>Stepper 04 is free</span>
        <span>4 lots waiting</span>
      </div>
      <table className={styles.table}>
        <thead>
          <tr>
            <th>Lot</th>
            <th>Product</th>
            <th>Step</th>
            <th>Waited</th>
          </tr>
        </thead>
        <tbody>
          {lots.map((lot) => (
            <tr key={lot.id} className={cx(lot.picked && styles.picked)}>
              <td>{lot.id}</td>
              <td>{lot.product}</td>
              <td>{lot.step}</td>
              <td>{lot.waited}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}

/** Setups: a tool's recipe timeline and the moment to change it. */
export function SetupChoice() {
  return (
    <div className={styles.ui} data-ui aria-hidden="true">
      <div className={styles.bar}>
        <span>Implanter 02</span>
        <span>Recipe B running</span>
      </div>
      <div className={styles.body}>
        <div className={styles.timeline}>
          <span>Recipe B · 3 lots</span>
          <span className={styles.change}>Change</span>
          <span>Recipe A · 5 lots</span>
        </div>
        <div className={styles.choice}>
          <span className={styles.on}>Change now</span>
          <span>After 2 more lots</span>
        </div>
      </div>
    </div>
  )
}

/** OHT dispatching: the vehicles that could fetch a waiting carrier. */
export function OhtVehicles() {
  const vehicles = [
    { id: 'OHT 14', distance: '42 m', state: 'Idle', chosen: true },
    { id: 'OHT 22', distance: '18 m', state: 'Loaded', chosen: false },
    { id: 'OHT 07', distance: '65 m', state: 'Idle', chosen: false },
    { id: 'OHT 31', distance: '90 m', state: 'Parking', chosen: false },
  ]
  return (
    <div className={styles.ui} data-ui aria-hidden="true">
      <div className={styles.bar}>
        <span>FOUP F-0318 ready</span>
        <span>Etch 05, port 2</span>
      </div>
      <div className={styles.list}>
        {vehicles.map((v) => (
          <div key={v.id} className={cx(styles.row, v.chosen && styles.chosen)}>
            <span>{v.id}</span>
            <span>{v.distance}</span>
            <span>{v.state}</span>
          </div>
        ))}
      </div>
    </div>
  )
}

/** Queue-time windows: how much of a lot's time limit between two steps is used. */
export function QueueTimeWindow() {
  return (
    <div className={styles.ui} data-ui aria-hidden="true">
      <div className={styles.bar}>
        <span>L-2041 · Clean to furnace</span>
        <span>Limit 4 h</span>
      </div>
      <div className={styles.body}>
        <div className={styles.track}>
          <div className={styles.fill} style={{ width: '79%' }} />
        </div>
        <div className={styles.split}>
          <span>3 h 10 waited</span>
          <span>50 min left</span>
        </div>
      </div>
    </div>
  )
}

/** The rule editor: a dispatching rule drawn as a flowchart. */
export function RuleFlow() {
  return (
    <div className={styles.ui} data-ui aria-hidden="true">
      <div className={styles.bar}>
        <span>Rule: protect queue time</span>
        <span>Saved</span>
      </div>
      <div className={styles.flow}>
        <span className={styles.node}>A tool is free</span>
        <span className={cx(styles.node, styles.decision)}>Any lot under 1 h of queue time left?</span>
        <div className={styles.branches}>
          <span className={cx(styles.node, styles.yes)}>Yes: run it first</span>
          <span className={styles.node}>No: earliest due date</span>
        </div>
      </div>
    </div>
  )
}

/** One block of a rule, as it sits on the canvas while you draw. */
export function DecisionNode() {
  return (
    <div className={styles.ui} data-ui aria-hidden="true">
      <div className={styles.flow}>
        <span className={cx(styles.node, styles.decision)}>Queue time under 1 h left?</span>
        <div className={styles.branches}>
          <span className={cx(styles.node, styles.yes)}>Yes</span>
          <span className={styles.node}>No</span>
        </div>
      </div>
    </div>
  )
}

/** The leaderboard before a strategy is entered. */
export function Leaderboard() {
  return (
    <div className={styles.ui} data-ui aria-hidden="true">
      <div className={styles.bar}>
        <span>Leaderboard · HVLM</span>
        <span>Lower is better</span>
      </div>
      <table className={styles.table}>
        <thead>
          <tr>
            <th>Rank</th>
            <th>Strategy</th>
            <th>QT violations</th>
            <th>Cycle time</th>
          </tr>
        </thead>
        <tbody>
          <tr>
            <td>–</td>
            <td>SMT2020 rules</td>
            <td>–</td>
            <td>–</td>
          </tr>
          <tr>
            <td>–</td>
            <td>Your strategy</td>
            <td>–</td>
            <td>–</td>
          </tr>
        </tbody>
      </table>
    </div>
  )
}

/** The ranking: the order in which the two scores are compared. */
export function RankKeys() {
  return (
    <div className={styles.ui} data-ui aria-hidden="true">
      <div className={styles.bar}>
        <span>Leaderboard order</span>
        <span>In this order</span>
      </div>
      <div className={styles.keys}>
        <div className={styles.key}>
          <b>1</b>
          <strong>The fab keeps flowing</strong>
          <span>required</span>
        </div>
        <div className={styles.key}>
          <b>2</b>
          <strong>Queue-time violations</strong>
          <span>fewest first</span>
        </div>
        <div className={styles.key}>
          <b>3</b>
          <strong>Mean cycle time</strong>
          <span>then shortest</span>
        </div>
      </div>
    </div>
  )
}
