export function Icon({ name, className = '' }: { name: 'shield' | 'refresh' | 'settings' | 'chevron' | 'check' | 'close' | 'sliders' | 'network' | 'cursor'; className?: string }) {
  const paths = {
    cursor: <path d="m4 3 5 17 3.2-6.3 5.4 6.1 2.5-2.3-5.6-6.2L21 9 4 3Z" />,
    sliders: <><path d="M4 7h4m5 0h7M4 17h8m5 0h3" /><circle cx="10.5" cy="7" r="2.5" /><circle cx="14.5" cy="17" r="2.5" /></>,
    network: <><circle cx="12" cy="12" r="9" /><ellipse cx="12" cy="12" rx="4" ry="9" /><path d="M3 12h18" /></>,
    shield: <path d="M12 3 4 6v6c0 5 5 8 8 9 3-1 8-4 8-9V6l-8-3Z" />,
    refresh: <><path d="M20 7v5h-5M4 17v-5h5" /><path d="M6.1 6.1A8 8 0 0 1 20 12M4 12a8 8 0 0 0 13.9 5.9" /></>,
    settings: <><path d="m9 3-1 3-3 1-2 3 2 2-1 3 3 3 3-1 2 2 3-1 1-3 3-1 1-3-2-2 1-3-3-2-3 1-2-2-2 1Z" /><circle cx="11.5" cy="11.5" r="3" /></>,
    chevron: <path d="m9 5 7 7-7 7" />,
    check: <path d="m5 12 4 4L19 6" />,
    close: <path d="m6 6 12 12M6 18 18 6" />,
  };
  return <svg className={className} width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">{paths[name]}</svg>;
}
