// A read-only card listing one configured set of values as chips: the project's ticket types, or its priorities with the
// priority edge each ticket row shows. The values come from the project's config.yml.

const NONE = 'None configured.';

interface TaxonomyCardProps {
  title: string;
  about: string;
  values: string[];
  edge?: boolean;
}

export function TaxonomyCard({ title, about, values, edge = false }: TaxonomyCardProps) {
  return (
    <section className="sec">
      <h2>{title}</h2>
      <p>{about}</p>
      {values.length === 0
        ? <p className="note">{NONE}</p>
        : (
          <div className="chips">
            {values.map((value) => (
              <span key={value} className="chip">
                {edge && <span className={`pri ${value}`} />}
                {value}
              </span>
            ))}
          </div>
        )}
    </section>
  );
}
