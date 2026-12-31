import { useNotices } from "../store/notices";
import { Icon } from "./Icon";

/** Brief message shown at the bottom of the window. */
export function Toast() {
  const message = useNotices((state) => state.message);
  const dismiss = useNotices((state) => state.dismiss);

  if (!message) {
    return null;
  }

  return (
    <div className="toast" role="status">
      <span>{message}</span>
      <button type="button" className="toast__close" aria-label="Dismiss" onClick={dismiss}>
        <Icon name="close" size={12} />
      </button>
    </div>
  );
}
