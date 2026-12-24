import type { ReactNode } from "react";
import styles from "./ProductPreview.module.css";

const ROWS = [
  ["Dhaka", "1,284", "৳ 4,102,650"],
  ["Chattogram", "731", "৳ 2,284,900"],
  ["Sylhet", "391", "৳ 1,196,320"],
  ["Khulna", "268", "৳ 804,175"],
  ["Rajshahi", "214", "৳ 655,040"],
] as const;

const Keyword = ({ children }: { children: ReactNode }) => (
  <span className={styles.keyword}>{children}</span>
);

/** A picture of Hermes at work, with made-up data. Hidden from screen readers. */
export function ProductPreview() {
  return (
    <div className={styles.window} aria-hidden="true">
      <div className={styles.tab}>orders_by_city.sql</div>

      <pre className={styles.code}>
        <Keyword>SELECT</Keyword> city, <Keyword>count</Keyword>(*) <Keyword>AS</Keyword> orders,{" "}
        <Keyword>sum</Keyword>(total) <Keyword>AS</Keyword> revenue{"\n"}
        <Keyword>FROM</Keyword> orders{"\n"}
        <Keyword>GROUP BY</Keyword> city{"\n"}
        <Keyword>ORDER BY</Keyword> revenue <Keyword>DESC</Keyword>
      </pre>

      <table className={styles.table}>
        <thead>
          <tr>
            <th>city</th>
            <th>orders</th>
            <th>revenue</th>
          </tr>
        </thead>
        <tbody>
          {ROWS.map(([city, orders, revenue]) => (
            <tr key={city}>
              <td>{city}</td>
              <td>{orders}</td>
              <td>{revenue}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
