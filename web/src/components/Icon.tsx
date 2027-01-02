import type { ReactNode, SVGProps } from "react";

/** Hand-drawn 1.5px symbols, sized for 16px optical use. */
export type IconName =
  | "sidebar"
  | "chevron-left"
  | "chevron-right"
  | "chevron-down"
  | "search"
  | "plus"
  | "ellipsis"
  | "sort"
  | "gear"
  | "bookmark"
  | "note"
  | "toc"
  | "close"
  | "check"
  | "books"
  | "reading"
  | "folder"
  | "trash"
  | "pin"
  | "offline"
  | "retry"
  | "expand"
  | "collapse"
  | "assistant";

const paths: Record<IconName, ReactNode> = {
  assistant: (
    <>
      <path d="M12 4.5l1.6 4 4 1.6-4 1.6-1.6 4-1.6-4-4-1.6 4-1.6z" />
      <path d="M18 15.5l.7 1.8 1.8.7-1.8.7-.7 1.8-.7-1.8-1.8-.7 1.8-.7z" />
    </>
  ),
  sidebar: (
    <>
      <rect x="3.5" y="4.5" width="17" height="15" rx="2.5" />
      <path d="M9.2 4.5v15" />
    </>
  ),
  "chevron-left": <path d="M14.5 6l-6 6 6 6" />,
  "chevron-right": <path d="M9.5 6l6 6-6 6" />,
  "chevron-down": <path d="M6 9.5l6 6 6-6" />,
  search: (
    <>
      <circle cx="11" cy="11" r="6.5" />
      <path d="M15.8 15.8L20 20" />
    </>
  ),
  plus: <path d="M12 5v14M5 12h14" />,
  ellipsis: (
    <>
      <circle cx="6" cy="12" r="1.15" fill="currentColor" stroke="none" />
      <circle cx="12" cy="12" r="1.15" fill="currentColor" stroke="none" />
      <circle cx="18" cy="12" r="1.15" fill="currentColor" stroke="none" />
    </>
  ),
  sort: <path d="M8 5v14M5 8l3-3 3 3M16 19V5M13 16l3 3 3-3" />,
  gear: (
    <>
      <path d="M12.22 2.6h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73v.18a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4.6a2 2 0 0 0-2-2z" />
      <circle cx="12" cy="12" r="3" />
    </>
  ),
  bookmark: <path d="M7 4.5h10a1 1 0 0 1 1 1V20l-6-3.6L6 20V5.5a1 1 0 0 1 1-1Z" />,
  note: (
    <>
      <path d="M5 6.5h9M5 11h9M5 15.5h5" />
      <path d="M15.8 19.2l3.7-3.7 1.6 1.6-3.7 3.7-2 .4z" />
    </>
  ),
  toc: <path d="M5 6h14M8.5 12h10.5M12 18h7" />,
  close: <path d="M6 6l12 12M18 6L6 18" />,
  check: <path d="M5 12.5l4.5 4.5L19 7.5" />,
  books: (
    <>
      <rect x="4" y="5" width="4.5" height="15" rx="1" />
      <rect x="10" y="5" width="4.5" height="15" rx="1" />
      <path d="M16.8 6.1l3.1.8-3.1 11.9-3.1-.8z" />
    </>
  ),
  reading: (
    <>
      <path d="M12 6.6C10.6 5.2 8.6 4.6 6.5 4.6H4v13.3h2.5c2.1 0 4.1.6 5.5 2 1.4-1.4 3.4-2 5.5-2H20V4.6h-2.5c-2.1 0-4.1.6-5.5 2z" />
      <path d="M12 6.6v13.3" />
    </>
  ),
  folder: (
    <path d="M4 7.5A1.5 1.5 0 0 1 5.5 6H9l2 2h7.5A1.5 1.5 0 0 1 20 9.5v8a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 17.5z" />
  ),
  trash: (
    <>
      <path d="M5 7h14M9.5 7V5h5v2M7 7l1 13h8l1-13" />
      <path d="M10.5 10.5v6M13.5 10.5v6" />
    </>
  ),
  pin: (
    <>
      <path d="M9.5 4.5h5l-.8 4.2 2.8 2.6v1.4H7.5v-1.4l2.8-2.6z" />
      <path d="M12 12.7V20" />
    </>
  ),
  offline: (
    <>
      <path d="M4.5 9.5A11 11 0 0 1 8 7.3M12 6.5a11 11 0 0 1 7.5 3M7 12.3a7 7 0 0 1 2-1.3M12 10.5a7 7 0 0 1 5 2" />
      <path d="M9.2 15.4a4 4 0 0 1 5.6 0" />
      <circle cx="12" cy="18.5" r="0.8" fill="currentColor" stroke="none" />
      <path d="M4 4l16 16" />
    </>
  ),
  retry: (
    <>
      <path d="M19 12a7 7 0 1 1-2.1-5" />
      <path d="M19 4.5V8h-3.5" />
    </>
  ),
  expand: (
    <path d="M9 4H5.5A1.5 1.5 0 0 0 4 5.5V9M15 4h3.5A1.5 1.5 0 0 1 20 5.5V9M20 15v3.5a1.5 1.5 0 0 1-1.5 1.5H15M9 20H5.5A1.5 1.5 0 0 1 4 18.5V15" />
  ),
  collapse: (
    <path d="M9 4v3.5A1.5 1.5 0 0 1 7.5 9H4M15 4v3.5A1.5 1.5 0 0 0 16.5 9H20M20 15h-3.5A1.5 1.5 0 0 0 15 16.5V20M4 15h3.5A1.5 1.5 0 0 1 9 16.5V20" />
  ),
};

interface IconProps extends Omit<SVGProps<SVGSVGElement>, "name"> {
  name: IconName;
  size?: number;
  filled?: boolean;
}

export function Icon({ name, size = 16, filled = false, ...rest }: IconProps) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill={filled ? "currentColor" : "none"}
      stroke="currentColor"
      strokeWidth={1.5}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      {...rest}
    >
      {paths[name]}
    </svg>
  );
}
