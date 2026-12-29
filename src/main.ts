import { mount } from 'svelte'
import App from './App.svelte'
import './styles/library.css'
import './styles/settings.css'
import './styles/android.css'
import { android } from './services/storage'
if (android) document.documentElement.classList.add('android')
mount(App, { target: document.getElementById('app')! })
