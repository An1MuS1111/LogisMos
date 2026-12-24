import { Tag } from "@blueprintjs/core";
import { Tick } from "@blueprintjs/icons";
import styles from "./HomePage.module.css";

export function HomePage() {
  return (
    <div className={styles.page}>
      <h1>Welcome to Hermes</h1>
      <p className={styles.intro}>Three steps from a file to an answer.</p>

      <ol className={styles.steps}>
        <Step number={1} title="Create your account" text="Your workspace is ready." isDone />
        <Step
          number={2}
          title="Upload a CSV file"
          text="Hermes finds the columns and turns the file into a table."
        />
        <Step
          number={3}
          title="Query it with SQL"
          text="Write a query and see the results right below it."
        />
      </ol>

      <section className={styles.tables}>
        <h2>Tables</h2>
        <p className={styles.empty}>No tables yet. They'll be listed here after your first upload.</p>
      </section>
    </div>
  );
}

interface StepProps {
  number: number;
  title: string;
  text: string;
  isDone?: boolean;
}

function Step({ number, title, text, isDone = false }: StepProps) {
  return (
    <li className={styles.step}>
      <span className={isDone ? styles.done : styles.number}>{isDone ? <Tick /> : number}</span>
      <div>
        <h2>{title}</h2>
        <p className={styles.text}>{text}</p>
      </div>
      {isDone ? <Tag minimal intent="success">Done</Tag> : <Tag minimal>Soon</Tag>}
    </li>
  );
}
