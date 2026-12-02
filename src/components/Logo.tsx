export function Logo({ size = 20 }: { size?: number }) {
  return (
    <svg
      className="pulsar-mark"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      aria-hidden="true"
    >
      <circle cx="12" cy="12" r="7.25" stroke="currentColor" strokeWidth="1.4" />
      <path d="M1.5 12h5.2l1.9-4.4 2.5 8.8 2.2-6.1 1.5 1.7h7.7" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
      <circle cx="12" cy="12" r="1.35" fill="currentColor" />
    </svg>
  );
}

export function PulseLine({ active = false }: { active?: boolean }) {
  return (
    <svg className={`pulse-line${active ? " is-active" : ""}`} viewBox="0 0 640 40" preserveAspectRatio="none" aria-hidden="true">
      <path
        d="M0 20h208l10-1 7-9 8 26 9-33 10 39 8-22 7 2h16l8-12 9 24 9-20 7 8h20l10-2 8-8 8 20 9-28 9 36 8-28 8 10 7 2h37l9-11 8 22 9-18 8 7h10l8-3 8-7 8 16 9-24 8 25 9-18 8 5h15l8-9 9 18 8-14 7 5h14l9-15 8 30 9-26 8 11 7 0h34l9-2 9-13 9 26 8-21 8 10h32l9-6 8-9 8 18 9-27 8 30 9-21 7 9h9l8-14 9 28 8-24 8 10h31l9-11 9 22 8-17 8 6h12l8-20 9 40 9-34 8 14h19l8-6 8-9 9 18 8-21 8 12h16l9-3 8-7 8 14 9-25 8 26 9-18 8 6h14l8-11 9 22 8-18 8 7h12l9-3 8 9 8-6h20v-1H640"
      />
    </svg>
  );
}
