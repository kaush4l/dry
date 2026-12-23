// The big rounded tile of the wall panel: icon, name, one line of state.
import type { ReactNode } from "react";

export function Tile({ icon, name, line, tone = "", href, onClick, hot, children }: {
  icon: ReactNode; name: string; line: string; tone?: string; href?: string; onClick?: () => void; hot?: boolean; children?: ReactNode;
}) {
  const body = (
    <>
      <span className={`tile-icon ${tone}`} aria-hidden="true">{icon}</span>
      <span className="tile-name">{name}</span>
      <span className="tile-line">{line}</span>
      {children}
    </>
  );
  const cls = `tile${hot ? " hot" : ""}`;
  if (href) return <a className={cls} href={href}>{body}</a>;
  if (onClick) return <button type="button" className={cls} onClick={onClick}>{body}</button>;
  return <div className={`${cls} still`}>{body}</div>; // nothing to press: not a button
}
