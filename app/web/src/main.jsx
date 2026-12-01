import { createRoot } from 'react-dom/client';
import './demo/base.css';
import './app.css';
import { App } from './App';

// No StrictMode, like the demo: GSAP timelines must not run twice.
createRoot(document.getElementById('root')).render(<App />);
