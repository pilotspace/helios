import { ThemeProvider } from "next-themes";
import { Shell } from "./components/layout";
import { Toaster } from "@/components/ui/sonner";

/**
 * Root application component.
 *
 * ThemeProvider (next-themes) wraps the entire tree so all descendants
 * can call useTheme(). `attribute="class"` instructs next-themes to add
 * class="dark" or class="light" to <html>, matching the CSS token
 * selectors in tokens.css. `defaultTheme="dark"` matches Helios's
 * warm-dark brand default. `enableSystem` activates OS prefers-color-scheme
 * detection when the user selects "System" in Appearance settings.
 *
 * ThemeSynchronizer (inside Shell) bridges useSettingsStore().theme →
 * next-themes setTheme() so the persisted preference is applied on load.
 */
function App() {
  return (
    <ThemeProvider
      attribute="class"
      defaultTheme="dark"
      enableSystem
      disableTransitionOnChange={false}
    >
      <Shell />
      <Toaster position="bottom-right" />
    </ThemeProvider>
  );
}

export default App;
