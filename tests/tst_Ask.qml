pragma ComponentBehavior: Bound

import QtQuick
import QtTest
import "../qml" as App

Item {
    id: host
    width: 1000
    height: 640

    Component {
        id: fixture
        Item {
            id: pane
            anchors.fill: host
            property string draft: ""
            property string scope: ""
            property var reference: null
            property var disclosure: ({})
            property alias controller: stub

            QtObject {
                id: stub
                property var state: ({turns:[], accounts:[{id:"a",address:"alpha@example.invalid"}],busy:false})
                readonly property string view: JSON.stringify(state)
                property string request: ""

                function submit(question, account, anchor) {
                    request = question + "/" + account + "/" + anchor
                    state = Object.assign({},state,{busy:true,turns:[{id:"one",question:question,
                        account:account || null,pending:true,answer:{reasoning:["Finding matching items…"],blocks:[]}}]})
                }
                function stop() {
                    const turn = state.turns[0]
                    state = Object.assign({},state,{busy:false,turns:[Object.assign({},turn,{pending:false,
                        answer:{status:"stopped",text:"Stopped",reasoning:turn.answer.reasoning,blocks:[]}})]})
                }
                function newChat() { state=Object.assign({},state,{busy:false,turns:[]}) }
                function openCitation(turn, block, citation) {
                    state=Object.assign({},state,{citation:state.turns[0].answer.blocks[block].citations[citation]})
                }
                function closeCitation() {state=Object.assign({},state,{citation:null})}
                function retry(turn) {request=turn}
                function loadMore(turn) {request=turn}
            }

            App.AskChat {
                anchors.fill: parent
                controller: stub
                draft: pane.draft
                account: pane.scope
                reference: pane.reference
                disclosureState: pane.disclosure
                onDraftEdited: value => pane.draft=value
                onAccountEdited: value => pane.scope=value
                onReferenceRemoved: pane.reference=null
                onDisclosureEdited: value => pane.disclosure=value
            }
        }
    }

    TestCase {
        name: "Ask"
        when: windowShown

        function test_send_progress_stop_and_citation() {
            const pane=createTemporaryObject(fixture,host)
            verify(pane)
            const input=findChild(pane,"questionField")
            const send=findChild(pane,"askSend")
            tryVerify(() => input.visible && send.visible)
            compare(send.enabled,false)
            pane.draft="What is in this photo?"
            pane.reference={id:"media",title:"Harbor",accounts:["a"]}
            pane.scope="a"
            tryCompare(send,"enabled",true)
            mouseClick(send)
            tryCompare(pane.controller,"request","What is in this photo?/a/media")
            compare(pane.draft,"")
            compare(pane.reference,null)
            tryCompare(send,"text","Stop")
            const reason=findChild(pane,"askReasoning")
            tryVerify(() => reason && reason.visible)
            mouseClick(reason)
            verify(pane.disclosure.one)
            mouseClick(send)
            tryCompare(send,"text","Send")
            const cite={media:{title:"Harbor",image:""},quote:"A kayak",frame_ms:2000}
            pane.controller.state=Object.assign({},pane.controller.state,{turns:[{
                id:"one",question:"What is in this photo?",pending:false,account:"a",
                answer:{status:"complete",reasoning:["Checked evidence"],blocks:[{text:"A kayak.",citations:[cite]}],
                    evidence:{rows:[],more:false}}
            }]})
            tryVerify(() => findChild(pane,"askAnswerBlock0") !== null)
            pane.controller.openCitation("one",0,0)
            tryCompare(pane.controller.state.citation,"quote","A kayak")
            const frameTime = findChild(pane, "askCitationFrameTime")
            tryCompare(frameTime, "visible", true)
            compare(frameTime.text, "Supporting video frame · 2 s")
            const back = findChild(pane, "askBackToChat")
            tryCompare(back, "visible", true)
            mouseClick(back)
            compare(pane.controller.state.citation,null)
        }

        function test_reference_scope_and_draft() {
            const pane=createTemporaryObject(fixture,host)
            pane.draft="Where?"
            pane.reference={id:"media",title:"Harbor",accounts:["a"]}
            pane.scope="b"
            const send=findChild(pane,"askSend")
            tryCompare(send,"enabled",false)
            pane.scope=""
            tryCompare(send,"enabled",true)
            compare(findChild(pane,"questionField").text,"Where?")
        }

        function test_removed_account_cannot_silently_become_all_accounts() {
            const pane = createTemporaryObject(fixture, host)
            pane.draft = "How many photos?"
            pane.scope = "a"
            const send = findChild(pane, "askSend")
            const selector = findChild(pane, "askAccount")
            tryCompare(send, "enabled", true)
            pane.controller.state = Object.assign({}, pane.controller.state, {accounts: []})
            tryCompare(send, "enabled", false)
            tryCompare(selector, "currentText", "Unavailable account")
            compare(pane.scope, "a")
            pane.scope = ""
            tryCompare(send, "enabled", true)
            tryCompare(selector, "currentText", "All accounts")
            compare(pane.draft, "How many photos?")
        }

        function test_scrolled_transcript_stays_in_place_during_reply() {
            const pane = createTemporaryObject(fixture, host)
            verify(pane)
            const transcript = findChild(pane, "askTranscript")
            const turns = Array.from({length: 24}, (_, index) => ({
                id: String(index), question: "Question " + index, pending: false,
                answer: {status:"complete",text:"One matching item.",reasoning:["Checked evidence"],blocks:[]}
            }))
            pane.controller.state = Object.assign({}, pane.controller.state, {turns: turns})
            tryCompare(transcript, "count", turns.length)
            transcript.follow = false
            transcript.positionViewAtIndex(4, ListView.Beginning)
            const position = transcript.contentY
            turns.push({id:"last",question:"Another question",pending:true,answer:{reasoning:["Finding matches…"],blocks:[]}})
            pane.controller.state = Object.assign({}, pane.controller.state, {turns: turns.slice()})
            tryCompare(transcript, "count", turns.length)
            compare(transcript.contentY, position)
            const jump = findChild(pane, "askJumpToLatest")
            tryCompare(jump, "visible", true)
            mouseClick(jump)
            tryCompare(transcript, "follow", true)
            tryCompare(transcript, "nearBottom", true)
        }
    }
}
