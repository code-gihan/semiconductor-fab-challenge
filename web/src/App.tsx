import { SiteFooter } from './components/SiteFooter/SiteFooter'
import { HomePage } from './pages/home/HomePage'

/** The site shell: the page, then the footer every page shares. New pages are routed here. */
export default function App() {
  return (
    <>
      <HomePage />
      <SiteFooter />
    </>
  )
}
