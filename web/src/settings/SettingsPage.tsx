import { useClientConfig } from "../api/queries";

export function SettingsPage() {
  const { data, isPending, isError } = useClientConfig();

  return (
    <section className="page">
      <header className="page__header">
        <h1 className="page__title">Settings</h1>
      </header>
      <dl className="settings">
        <dt>Server</dt>
        <dd>
          {isPending && "Checking…"}
          {isError && "Unreachable"}
          {data && `Libris ${data.version}`}
        </dd>
      </dl>
    </section>
  );
}
