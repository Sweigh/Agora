import { createSignal, For, Show } from "solid-js";

// Toast notification interface
export interface ToastNotification {
  id: string;
  title: string;
  message: string;
  type: 'success' | 'warning' | 'error';
  duration?: number; // ms, default 5000
}

// Global toast state and functions
const [toasts, setToasts] = createSignal<ToastNotification[]>([]);

// Generate unique ID for each toast
let toastCounter = 0;
const generateId = () => `toast-${++toastCounter}-${Date.now()}`;

// Show a toast notification
export function showToast(options: Omit<ToastNotification, 'id'>) {
  const id = generateId();
  const duration = options.duration ?? 5000;

  const toast: ToastNotification = {
    ...options,
    id,
    duration,
  };

  // Add toast to the list
  setToasts((prev) => [...prev, toast]);

  // Auto-dismiss after duration
  if (duration > 0) {
    setTimeout(() => {
      dismissToast(id);
    }, duration);
  }

  return id;
}

// Dismiss a specific toast
export function dismissToast(id: string) {
  setToasts((prev) => prev.filter((t) => t.id !== id));
}

// Clear all toasts
export function clearAllToasts() {
  setToasts([]);
}

// Toast container component
export function ToastContainer() {
  return (
    <div class="toast-container">
      <For each={toasts()}>
        {(toast) => (
          <div
            class={`toast toast-${toast.type}`}
            onClick={() => dismissToast(toast.id)}
          >
            <div class="toast-icon">
              <Show when={toast.type === 'success'}>
                <svg viewBox="0 0 24 24" fill="currentColor">
                  <path d="M9 16.17L4.83 12l-1.42 1.41L9 19 21 7l-1.41-1.41L9 16.17z"/>
                </svg>
              </Show>
              <Show when={toast.type === 'warning'}>
                <svg viewBox="0 0 24 24" fill="currentColor">
                  <path d="M12 2L1 21h22L12 2zm0 3.99L19.53 19H4.47L12 5.99zM11 10v4h2v-4h-2zm0 6v2h2v-2h-2z"/>
                </svg>
              </Show>
              <Show when={toast.type === 'error'}>
                <svg viewBox="0 0 24 24" fill="currentColor">
                  <path d="M12 2C6.48 2 2 6.48 2 12s4.48 10 10 10 10-4.48 10-10S17.52 2 12 2zm1 15h-2v-2h2v2zm0-4h-2V7h2v6z"/>
                </svg>
              </Show>
            </div>
            <div class="toast-content">
              <div class="toast-title">{toast.title}</div>
              <div class="toast-message">{toast.message}</div>
            </div>
            <button class="toast-close" aria-label="Dismiss notification" onClick={(e) => { e.stopPropagation(); dismissToast(toast.id); }}>
              <svg viewBox="0 0 24 24" fill="currentColor">
                <path d="M19 6.41L17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12 19 6.41z"/>
              </svg>
            </button>
          </div>
        )}
      </For>
    </div>
  );
}
