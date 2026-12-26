export type RegisterCardState = 'found' | 'not_found' | 'blind_spot';

export function RegisterCheckCard({ state, name, register, retrieved, detail }: { state: RegisterCardState; name: string; register: string; retrieved: string; detail: string }) {
  return <article className={`register-check-card ${state}`} dir="auto"><span className="eyebrow">Government register · {retrieved}</span><h3>{name}</h3><strong>{state === 'found' ? `Listed on ${register}` : state === 'not_found' ? `Not found on ${register} — review needed` : `${register} is unavailable`}</strong><p>{detail}</p><small>The register shows current entries, not status on the date of interest. This is not a legal-status verdict.</small></article>;
}
