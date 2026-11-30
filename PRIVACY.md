# DOMINION Privacy Policy

**Last updated:** 2026-11-30 · **Version:** 1.0
**한국어 정본:** [개인정보처리방침](https://dominionai.kr/privacy.html)

DOMINION is an open-source, local-first AI agent workspace: a Rust execution
engine and SDK, and a desktop application for macOS and Windows. It is published
by Dominion (도미니온, "we", "us") together with the website
[dominionai.kr](https://dominionai.kr) and the source repository
[github.com/hushmind3/dominion](https://github.com/hushmind3/dominion).

The application is designed to run on your own computer. We do not operate a
service that receives your conversations, your files, your tool output or your
API keys. This policy describes the little that does leave your machine, and
what it leaves for.

## 1. Scope

This policy covers the website `dominionai.kr`, the documentation and release
pages we publish, email support, and the DOMINION desktop application and SDK.

It does not cover the services you choose to connect from inside the
application. Your model provider, the messaging channels you add, and any MCP
tool server you configure are separate services with their own terms and
privacy policies (see sections 6 and 7).

## 2. What we do not collect

- The website has no accounts, sign-in, comments or forms.
- The website uses no cookies, advertising identifiers or visitor analytics,
  and keeps no access-log or traffic statistics of its own.
- The application contains no usage analytics, telemetry or crash-reporting
  agent that sends data to us.
- We do not ask for, and do not receive, your API keys, conversations, files or
  tool results.

## 3. Website, hosting and downloads

The website is a set of static pages. Delivering them requires the hosting
provider to process technical data:

- **Cloudflare, Inc.** serves and protects the site; connection IP, browser
  information, the requested URL and the request time may be processed to
  deliver the page and to block abuse.
- **GitHub, Inc.** hosts the source code and the installers. Download buttons
  resolve the newest release by asking GitHub's public API (`api.github.com`)
  from your own browser, so your IP address is sent to GitHub at that moment.
  With JavaScript disabled or blocked, the page links to the GitHub releases
  page instead and no such request is made.

We do not combine these technical records with anything else, and we do not
build visitor profiles.

## 4. Email

If you write to us, we process what you send so that we can reply:

- **What:** your email address, your name or affiliation if you state it, the
  content of your message, and any attachment.
- **Why:** to answer your question, to investigate a bug, and to contact you
  about it if needed.
- **How long:** we delete the exchange once the matter is closed. A repeated
  thread or an ongoing dispute may be kept until it is resolved.
- **Basis:** your own request, sent to us for that purpose.

Please do not put resident registration numbers, bank account numbers,
passwords or API keys in an email, and mask personal information when you send
a screenshot.

## 5. The desktop application

DOMINION stores its working data on your computer and not on ours:

- **Conversations and memory:** transcripts, tool results, approvals and your
  corrections are written to a local SQLite database on your machine.
- **Credentials:** model API keys and account grants are kept locally (account
  grants in the application's local encrypted vault). They are never sent to us;
  they are used only for the provider or service you configured.
- **Approvals:** file, shell and HTTP tools act only within the workspace and
  permission scope you approve, and their results are recorded locally.
- **No outbound reporting:** nothing about your use of the application is sent to
  us automatically.

Deleting the application or its local data removes those records from your
computer. Backups, exports and deletion are under your control; we hold no copy
and cannot delete them for you.

## 6. Model providers, connected accounts and channels

- **Inference:** when you point the application at a cloud model provider, the
  content of that request (your prompt, the context selected for it, and any
  tool output it includes) is sent to that provider and handled under its terms.
  When you run a local model, the request does not leave your machine.
- **Connected accounts:** if you connect an account such as GitHub, the
  application completes the provider's own authorization flow and stores the
  resulting grant in its local encrypted vault. We are not a party to that
  connection.
- **Channels:** messages sent through a channel you add, such as Telegram or
  Discord, are stored by that service as well.
- **MCP tool servers:** a server you configure receives the tool calls and
  arguments the model sends to it, and may process them outside your machine.

Choose providers and servers whose policies you accept; they are independent of
this one.

## 7. Sharing and third parties

We do not sell, rent or trade personal data, and we do not share it for
advertising. We disclose data only if a lawful request requires it, following
the applicable legal procedure.

## 8. International transfer

Running the website and answering email involves service providers outside
Korea:

| Recipient | Purpose | Data |
| --- | --- | --- |
| GitHub, Inc. (US) | Source and installer distribution, release lookup | Connection IP, browser information, request records |
| Cloudflare, Inc. (US) | Website hosting, delivery and security | Connection IP, request records |
| Google LLC (US) | Receiving and keeping support email (Gmail) | Email address, message content |

If you would rather not send email, you can open an issue in the public
repository instead; issue content is public.

## 9. Retention

Personal data is deleted without undue delay once the purpose is served.
Electronic records are deleted irrecoverably. Where law requires a retention
period, the data is kept for that period and then deleted. We operate no member
database, so the only personal data we hold at rest is the support email in our
mailbox.

## 10. Your rights

You may ask us to:

- tell you what we hold about you and let you review it,
- correct anything inaccurate,
- delete it, or stop processing it.

Write to **hushmind@gmail.com**. We will respond within 10 days, to the extent
we can verify that the request is yours. Data the application stored on your own
computer is yours to delete; because we hold no copy, we cannot delete it for
you.

## 11. Security

- We process only the minimum needed for the website and for answering email.
- The website is served over HTTPS, with the hosting provider's protections.
- Access to the mailbox used for support is limited to the operator, protected by
  two-factor authentication.
- Application API keys and local data live on your computer, so the security of
  that computer — account protection and disk encryption — is part of keeping
  them safe.

## 12. Children

The website and the software are not directed at children under 14, and we do
not knowingly collect their personal data. If we learn that a child's data
reached us through a support email, we delete it without delay.

## 13. Changes

If this policy changes, we publish the new version on this page with its
effective date. A material change in what we process, or why, is announced on
the website before it takes effect.

## 14. Contact

Operator: Dominion (도미니온), Republic of Korea
Privacy contact: **hushmind@gmail.com**

The Korean version at
[https://dominionai.kr/privacy.html](https://dominionai.kr/privacy.html) is the
authoritative text and also carries the operator's business information for
Korean law. This English version is provided for readers of the repository.
