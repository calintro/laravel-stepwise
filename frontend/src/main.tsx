import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

// Latin subsets only: the crate embeds these woff2 files, so every extra
// subset costs shipped bytes for glyphs the console never renders.
import '@fontsource/plus-jakarta-sans/latin-400.css';
import '@fontsource/plus-jakarta-sans/latin-500.css';
import '@fontsource/plus-jakarta-sans/latin-600.css';
import '@fontsource/plus-jakarta-sans/latin-700.css';
import '@fontsource/commit-mono/latin-400.css';
import '@fontsource/commit-mono/latin-700.css';

import './index.css';
import { App } from './App';

const container = document.getElementById('stepwise-root');

if (container) {
  createRoot(container).render(
    <StrictMode>
      <App />
    </StrictMode>,
  );
} else {
  console.error('[stepwise] Mount node #stepwise-root was not found.');
}
