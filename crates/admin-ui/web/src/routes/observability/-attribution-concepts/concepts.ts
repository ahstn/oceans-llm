import {
  Analytics01Icon,
  FlowIcon,
  GitPullRequestIcon,
  Layers01Icon,
  Robot01Icon,
  Rocket01Icon,
  Shield01Icon,
  UserIcon,
} from '@hugeicons/core-free-icons'
import type { IconSvgElement } from '@hugeicons/react'
import { lazy, type ComponentType } from 'react'

import { type ConceptWindow } from './metrics'

type ConceptProps = { days: ConceptWindow }

export type Concept = {
  id: string
  label: string
  icon: IconSvgElement
  question: string
  component: ComponentType<ConceptProps>
}

// Each concept loads on its own, so Recharts and the sample generator stay out of the route chunk.
export const CONCEPTS: Concept[] = [
  {
    id: 'impact',
    label: 'Impact',
    icon: Analytics01Icon,
    question: 'What did AI deliver, and what did it cost?',
    component: lazy(() => import('./concept-impact')),
  },
  {
    id: 'outcomes',
    label: 'Session outcomes',
    icon: FlowIcon,
    question: 'Where does agent work, and agent spend, end up?',
    component: lazy(() => import('./concept-outcomes')),
  },
  {
    id: 'delivery',
    label: 'Delivery',
    icon: Rocket01Icon,
    question: 'How does AI change lead time, batch size and stability (DORA)?',
    component: lazy(() => import('./concept-delivery')),
  },
  {
    id: 'pull-requests',
    label: 'Pull requests',
    icon: GitPullRequestIcon,
    question: 'What went into each PR: AI share, sessions, cost and time to merge?',
    component: lazy(() => import('./concept-pull-requests')),
  },
  {
    id: 'repositories',
    label: 'Repositories',
    icon: Layers01Icon,
    question: 'Which codebases are agent-ready, and which need harness work?',
    component: lazy(() => import('./concept-repositories')),
  },
  {
    id: 'agents',
    label: 'Agents & models',
    icon: Robot01Icon,
    question: 'Which harness and model pairs turn spend into shipped code?',
    component: lazy(() => import('./concept-agents')),
  },
  {
    id: 'durability',
    label: 'Durability',
    icon: Shield01Icon,
    question: 'Does AI code last, and what would we need to collect to know?',
    component: lazy(() => import('./concept-durability')),
  },
  {
    id: 'my-work',
    label: 'My work',
    icon: UserIcon,
    question: 'How is my own work with agents changing over time?',
    component: lazy(() => import('./concept-my-work')),
  },
]
